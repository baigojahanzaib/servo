# Browser gap analysis §4 — reliability hardening vs big-4

## What feather HAS
- **Per-tab crash isolation**: `hard_fail: false` + panic-hook → constellation tears down and reloads only the crashed pipeline. Verified working — the panic delegate arm logs `[tab-crash]`. Largest historical crash class (script-thread panics) fully covered.
- **WebGL thread panic containment** (#374): one canvas panic no longer kills all canvases session-wide.
- **Hang detection watchdog**: input-vs-repaint heuristic, conservative thresholds, honest pill UI offering reload rather than force-kill.
- **Crash capture**: platform crashdump machinery (windows register/stack capture for silent heap corruption; linux variant exists).
- **Never-crash-the-app rule enforcement**: media panic masking fixed (#330), never-block-in-gst-callback deadlock fixes, try_lock patterns in callbacks.
- **Metrics/diag infrastructure**: JSONL telemetry, gpu self-diagnostics.

## What big-4 has that feather lacks
1. **Process-level isolation as reliability** — in Chrome a renderer crash never takes down even the crashing TAB's siblings in the same process, let alone GPU/compositor. Feather's crash isolation is thread-level within one process: a panic in a SHARED thread (compositor, net, the webgl thread pre-#374) or any SIGSEGV/SIGBUS still kills the whole browser (inc-67). This is the same architectural gap as §2 security — one fix (multiprocess) serves both.
2. **Automatic crash reporting** — big-4 phone home crashdumps symbolized at scale; feather's crashdump is local-only, no aggregation — systematic crashes stay invisible.
3. **Session restoration after crash** — Chrome/FF restore the full session after a whole-browser crash; feather's session restore is for intentional restarts; crash-triggered restore depth unverified.
4. **GPU process isolation** — big-4 survive GPU driver crashes transparently (restart GPU process); feather's GL lives in-process — a driver fault is fatal.
5. **Hardened allocator / partition alloc** — big-4 use exploit-resistant allocators; feather uses jemalloc (good performance, not exploit-hardened) — marginal reliability relevance but part of the posture.
6. **Fuzzing infrastructure** — servo upstream has some fuzzing; no continuous fuzzing pipeline comparable to ClusterFuzz (which finds hundreds of Chrome bugs/year). This is a structural quality gap: big-4 reliability is *measured and enforced* by fuzzing scale.

## Honest verdict
Reliability hardening is paradoxically one of feather's STRONGER stories for the thread-panic classes — the crash isolation arc of the last week (crash isolation wiring, webgl containment, media panic fixes) means the common cases degrade gracefully. The residual is architectural: anything signal-class or in a shared thread is whole-browser-fatal, and there's no measurement pipeline (fuzzing, crash aggregation) to even know the real-world crash rate. Daily-driver impact: MODERATE — the browser is usable day-to-day (verified in dogfooding) but a single bad-site SIGSEGV loses all tabs, and nothing tells us how often that happens.
