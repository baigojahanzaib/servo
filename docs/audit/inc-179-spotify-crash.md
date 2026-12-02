# Increment 179 — Spotify whole-process SIGSEGV reproduced on Linux: crash inside SpiderMonkey FFI

## Reproduction

`open.spotify.com` on the release binary (post-titlefix, post-LCP-flip), Xvfb harness:

- Run 1: survived 60s+ but content never booted (blank shell at 60s)
- Runs 2-4 (incl. debug binary): **whole-process SIGSEGV ~2 seconds into load** — `=== CRASH signal 11 ===` caught by feather's crash handler. Intermittent timing, deterministic destination.

Corroborates the windows lane's inc-176 (spotify whole-process access violation, servo#573) — the crash is cross-platform, not windows-specific. Violates the fleet rule "crashes must never kill the app".

## Evidence

Crash-time log tail: recaptcha enterprise `webworker.js` fetch in flight, `cast_sender.js`, `apresolve.spotify.com` — heavy early-JS activity. Repeated `Resuming an already resumed timer` warnings in the seconds before death (also seen in non-crashing runs — likely unrelated noise).

Symbolized backtrace (debug binary, addr2line): the crash is inside **`JS::IsPromiseObject`** in mozjs_sys — a raw memory-access violation in SpiderMonkey, not a Rust panic (no panic message anywhere; the crash handler's signal-11 path fires). Frame chain descends into mozjs before resolution degrades in the stripped frames.

## Interpretation (inference, not verified)

SIGSEGV inside a simple JSAPI introspection call means one of:
1. A corrupted/invalid object pointer passed across the mozjs FFI boundary — the same failure family as the stencil-compile ABI repair (servo#319); possibly another ABI edge the repair didn't cover
2. GC memory corruption surfacing at the next JSAPI touchpoint — consistent with the intermittent timing (crash depends on GC scheduling)
3. A use-after-free of a JS object rooted incorrectly in servo's dom bindings — heavy-JS pages (spotify creates workers + recaptcha enterprise + wasm in the first seconds) stress rooting patterns light pages never touch

The `IsPromiseObject` callsite is generic — SpiderMonkey checks promise-ness in many internal paths; the crash location is the messenger, not the culprit. The culprit is whatever corrupted the object graph.

## Why this is the top correctness item now

Spotify is a tier-0 consumer app, the crash kills the whole browser process (no crash isolation — single-process architecture), it reproduces cross-platform, and it fires in the first seconds of load — nothing user-actionable avoids it. Until crash isolation lands (multiprocess arc), every SIGSEGV of this class is a full browser kill.

## Dig entry points

1. Repro rate is high (~2/3 within seconds) — a gdb-captured run would give exact frames: `gdb -batch -ex run -ex bt` on the debug binary; wasm/GC thread frames matter
2. Check whether the crash reproduces with `--disable-gc` style mozjs tuning knobs (js_mem prefs) — discriminates GC-corruption vs FFI-ABI
3. The mozjs FFI surface for promise objects: grep `IsPromiseObject` uses in script/dom — the direct callsites are few and reviewable
4. Compare timing correlation: does the crash always follow the recaptcha webworker.js load? Worker+blob+promise interaction is a candidate stressor
