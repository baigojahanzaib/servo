# Audit increment 91 — macOS WebDriver screenshot reliability

## Status

In progress on the macOS lane, 2026-12-02.

## Environment bring-up facts

- Machine: macOS arm64 VM, Darwin 25.6.0.
- Fresh checkouts: `baigojahanzaib/feather` main and `baigojahanzaib/servo` feather-engine.
- The shell's relative path dependency expects the effective layout `feather/` beside `repos/servo`; on this machine a symlink was created at `/Users/devin/repos/repos/servo` pointing to `/Users/devin/repos/servo`.
- Required manual setup because the VM image did not have the Servo toolchain on PATH:
  - `brew install cmake ninja pkg-config uv`
  - `./mach bootstrap --yes` installed the GStreamer 1.22.3 runtime+devel packages successfully.
  - Rust 1.99.1 was installed by rustup, but `~/.cargo/bin` did not exist; direct PATH use of `$HOME/.rustup/toolchains/1.99.1-aarch64-apple-darwin/bin` was required.
  - `cargo`/`mach` invocations need `PKG_CONFIG_PATH=/Library/Frameworks/GStreamer.framework/Versions/1.0/lib/pkgconfig` when not using mach's environment.
- Disk hygiene: the failed debug `cargo check` target was removed, freeing about 4.4GB and returning free disk from ~19GB to ~23GB.

## First blocker: servoshell does not compile at feather-engine tip

Release build fails in servoshell because the engine/workspace now uses AccessKit 0.25.2 while servoshell's egui 0.34.3 stack uses AccessKit 0.24.0. Errors are type mismatches in:

- `ports/servoshell/desktop/gui.rs` (`TreeUpdate` into egui's accesskit adapter)
- `ports/servoshell/desktop/headed_window.rs` (`TreeId::ROOT` comparison)
- `ports/servoshell/desktop/webview_widget.rs` (`TreeId`/`Affine` types in the graft node)

This is the same accesskit breakage noted in inc-50 as servo#364-era fallout. It blocks every macOS servoshell verification, including the screenshot investigation.

Resolved by upgrading the workspace servoshell egui stack from 0.34.3 to 0.37.0, matching both feather shell-new and AccessKit 0.25. Landed as servo PR #412. Without this repair no current servoshell binary can be produced on macOS.

## Screenshot investigation plan once servoshell builds

Reproduce `/screenshot` against three localhost cases:

1. static page — expected PASS control;
2. continuous rAF-driven visual churn — suspected readiness starvation;
3. complete DOM with an image response that never finishes — suspected permanent readiness block.

Harness files currently in `/tmp/feather-shot-harness/` on the macOS VM:

- `server.py` serves the three cases on port 8917;
- `probe.py` creates a WebDriver session with `pageLoadStrategy: none`, navigates, waits 3s, then times `/screenshot`.

Leading mechanism hypothesis: `WebView::take_screenshot` currently uses reftest-style readiness (document complete, no pending images/fonts/rendering updates). That is stronger than WebDriver's screenshot semantics and can starve forever on animated/video-heavy or never-quiescent pages. If confirmed, lane-scale mechanism fix is a best-effort WebDriver screenshot path that captures after an animation-frame/render without waiting for full reftest readiness, while preserving strict readiness for reftest/embedder screenshot users.

## Measured evidence so far

After the egui/AccessKit build repair, release servoshell launched headlessly with WebDriver on macOS. Renderer is `Apple Software Renderer`, GL 4.1.

Before the readiness repair:

- `/static`: WebDriver `/screenshot` HTTP 200 in 0.04s; PNG 1024x740; blue control pixels correct.
- `/raf`: HTTP 200 in 0.02s; PNG 1024x740; red animated control visible. Ordinary rAF churn does not reproduce starvation.
- `/slow` navigation, where an initial `<img>` response never completes: navigation and screenshot did not complete. Log stops after the never-ending image response; no `TakeScreenshot` command was reached because the navigation command itself remained open.
- Inserting the same never-ending image after a completed load did **not** reproduce a screenshot hang: HTTP 200 in 0.09s. Once `load` has fired, this image state is not enough to block readiness.

Additional root cause found while reproducing `/slow`: `pageLoadStrategy: "none"` was never applied because session capability matching used `serde_json::Value::to_string()`, producing `"none"` including quotes. This is a separate WebDriver mechanism bug and explains why the navigation command remained open even when the client requested no load waiting.

## Repair

Two mechanism-level changes are on branch `devin/mac-webdriver-screenshot-readiness`:

1. Correct `pageLoadStrategy` parsing by matching string values with `Value::as_str()`.
2. Split screenshot readiness into modes:
   - `Complete` preserves the existing reftest/embedder behavior (document loaded, render-blocking work done, images/fonts ready, no `reftest-wait`/`test-wait`).
   - `CurrentRendering` is used only by WebDriver screenshots and skips document/resource/reftest readiness gates while still waiting for rendering to reflect the current document.

The readiness mode is carried through renderer → constellation → script and back so strict and WebDriver screenshot requests do not satisfy one another.

## Post-repair verification so far

Release build succeeded in 2m29s after the readiness plumbing change. With the repaired binary:

- `/testwait` (`<html class="test-wait">`, purple control): HTTP 200 in 0.05s; purple pixels correct. This is the decisive strict-readiness bypass case: strict capture intentionally waits forever, while WebDriver must not.
- `/static`: HTTP 200 in 0.03s; blue pixels correct.
- `/raf`: HTTP 200 in 0.04s; red control visible.
- slow image inserted after load: HTTP 200 in 0.04s; page pixels correct.

Final verification after both repairs, release build on macOS:

- direct `/slow` navigation with `pageLoadStrategy: none`: Navigate HTTP 200; screenshot HTTP 200 in 0.03s; PNG 1024x740; green control pixels correct despite the image response never completing.
- `/testwait`: Navigate HTTP 200; screenshot HTTP 200 in 0.03s; purple pixels correct.
- `/raf`: Navigate HTTP 200; screenshot HTTP 200 in 0.03s; red control visible.

This establishes a reliable WebDriver screenshot path on macOS for ordinary, continuously animated, reftest-wait, and never-finishing-resource pages. The raw GL readback path was never the bottleneck; the failures were the servoshell build break, incorrect page-load-strategy parsing, and reuse of strict reftest readiness for WebDriver captures.

## Open evidence gaps

- Whether macOS full-screen `screencapture` is sufficient for headed shell verification. A raw full-screen capture already works on this VM (`/tmp/mac-screen-test.png`, 1600x1200 PNG).
