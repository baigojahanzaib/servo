# Inc 67 — github WebGL signal-10 dig: non-reproducing, instrumentation path banked

## What is known (from docs/github-video-residual.md)
A github.com probe died with signal 10 (SIGBUS) in the WebGL thread after repeated `Failed to create vertex array with error code 502` (GL_INVALID_OPERATION) warnings, ending inside `webgl_thread::WebGLImpl::apply`. Process-fatal — violates the crashes-must-never-kill-the-app rule.

## This session's reproduction attempt (negative)
Live github.com load on the debug build, 75+ seconds: zero vertex-array warnings, zero crash, process healthy throughout. The crash is intermittent — the original evidence noted it appeared in a *repeated-probe* context. Non-reproduction on a single load means the dig cannot proceed empirically without either repetition automation or luck.

## Mechanism notes for the next attempt
- Error 502 on `create_vertex_array` (webgl_thread.rs:3169) repeating is itself abnormal on llvmpipe — VAO creation failing with INVALID_OPERATION typically means the GL context is corrupted/lost or being used from the wrong thread. The repetition suggests a pathological loop, not a one-off.
- SIGBUS in llvmpipe usually means mmap'd memory truncation or alignment — but surfacing it inside `WebGLImpl::apply` after VAO failures points at state corruption cascading.
- The verdict that matters architecturally: even if the GL state corrupts, a crash in the WebGL thread currently kills the whole process. Servo's isolation model should treat webgl thread death like a pipeline panic — contained, canvas lost, app survives. THAT is the mechanism-level fix aligned with the crashes-never-kill rule, and it does not require reproducing the original corruption: the containment gap exists regardless of what the corruption trigger is.

## Static containment audit (completed — verdict concrete)
- WebGL runs **in-process only**: `webgl_mode/mod.rs` exposes solely `inprocess::WebGLComm` — there is NO out-of-process GL mode in servo. One `WebGLThread` serves all pipelines on a single dedicated thread (`run_on_own_thread`).
- Rust **panics** in that thread are already process-survivable in the trivial sense (thread unwinds, process continues) but there is no recovery or containment: the receiver dies, subsequent canvas messages blackhole or panic on the disconnected channel, and no constellation-level "webgl died" notification exists. Every canvas in every tab is dead for the rest of the session, silently.
- **SIGBUS/SIGSEGV are process-fatal regardless** — no in-process containment is possible for the original github crash class. The genuine fix is out-of-process GL rasterization, which is upstream-scale architecture.

## Recommended next step (lane-scale, no repro needed)
The lane-scale gap worth fixing: **panic-containment for the webgl thread does not exist** — a rust panic silently kills all canvases session-wide. A watchdog that detects thread death (join handle / channel liveness) and surfaces it to the constellation as a contained failure (webgl context loss events to canvases, which IS a spec'd webgl concept — `webglcontextlost`) would convert silent session-wide degradation into correct per-canvas behavior. That is implementable without reproducing anything. The signal-class itself (SIGBUS) is only fixable by out-of-process GL — upstream-scale, do not chase the intermittent trigger.
