# Inc 63 — a11y empirical verdict: engine pipeline exists, SHELL integration absent

## Empirical result (Linux, AT-SPI)
Harness: pyatspi tree-walk against feather running a semantic test page (headings, links, buttons, labeled inputs, lists). Result: **zero applications on the AT-SPI desktop** — feather does not register on the accessibility bus at all. at-spi2 processes were running; the bus itself was functional.

## Root cause — pinned exactly
1. `accesskit_unix` (the crate that bridges accesskit trees to AT-SPI) is **nowhere in feather's dependency tree** — absent from shell-new/Cargo.lock entirely.
2. feather shell-new builds `egui-winit` with `default-features = false, features = ["clipboard"]` — the `accesskit` feature is off, so even the shell's own UI chrome is invisible to screen readers. (servoshell upstream enables it: `features = ["accesskit", "clipboard", "wayland"]`.)
3. Even with the egui feature on, that only covers shell chrome. The WEB CONTENT tree — which the engine genuinely produces (inc-62: live accesskit pipeline in the script crate with incremental damage tracking) — needs explicit wiring: servoshell bridges servo's accesskit tree updates into the platform adapter; feather shell-new has no such bridge (zero accesskit references in shell-new/src).

## Verdict
a11y on feather-linux: **ABSENT end-to-end, but the gap is shell integration, not engine**. The expensive part (DOM → accesskit tree with correct mutation damage) already exists in the engine. What is missing is the last-mile: accesskit_unix adapter + plumbing servo's tree updates through the shell's window.

## Repair shape (multi-hour but well-defined)
1. Enable egui-winit accesskit feature in shell-new (shell chrome — trivial one-line).
2. The web-content bridge: copy the wiring pattern from ports/servoshell — servo emits accesskit tree updates (components/servo consumes them via accesskit_consumer); the shell must instantiate accesskit_unix::Adapter attached to the winit window and feed it those updates. Entry point for the pattern: ports/servoshell accesskit usage.
3. Re-run the pyatspi harness in this increment — discriminators: feather app visible on desktop, link/button/heading roles with correct names.
