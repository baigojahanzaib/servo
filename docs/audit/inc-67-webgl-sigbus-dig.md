# Inc 67 — github WebGL signal-10 dig: non-reproducing, instrumentation path banked

## What is known (from docs/github-video-residual.md)
A github.com probe died with signal 10 (SIGBUS) in the WebGL thread after repeated `Failed to create vertex array with error code 502` (GL_INVALID_OPERATION) warnings, ending inside `webgl_thread::WebGLImpl::apply`. Process-fatal — violates the crashes-must-never-kill-the-app rule.

## This session's reproduction attempt (negative)
Live github.com load on the debug build, 75+ seconds: zero vertex-array warnings, zero crash, process healthy throughout. The crash is intermittent — the original evidence noted it appeared in a *repeated-probe* context. Non-reproduction on a single load means the dig cannot proceed empirically without either repetition automation or luck.

## Mechanism notes for the next attempt
- Error 502 on `create_vertex_array` (webgl_thread.rs:3169) repeating is itself abnormal on llvmpipe — VAO creation failing with INVALID_OPERATION typically means the GL context is corrupted/lost or being used from the wrong thread. The repetition suggests a pathological loop, not a one-off.
- SIGBUS in llvmpipe usually means mmap'd memory truncation or alignment — but surfacing it inside `WebGLImpl::apply` after VAO failures points at state corruption cascading.
- The verdict that matters architecturally: even if the GL state corrupts, a crash in the WebGL thread currently kills the whole process. Servo's isolation model should treat webgl thread death like a pipeline panic — contained, canvas lost, app survives. THAT is the mechanism-level fix aligned with the crashes-never-kill rule, and it does not require reproducing the original corruption: the containment gap exists regardless of what the corruption trigger is.

## Recommended next step (lane-scale, no repro needed)
Audit how webgl thread panic/crash propagates: the thread is spawned per-canvas or shared; a SIGBUS is not a rust panic so catch_unwind does not apply — but the far more common webgl failures ARE panics, and panic propagation/containment for the webgl thread is auditable statically. If panics already propagate to constellation as pipeline death, the remaining gap is only true signals (SIGBUS/SIGSEGV), which are inherently process-fatal in-process — the real architectural answer is moving GL rasterization out-of-process, upstream-scale. Document the verdict; do not chase the intermittent trigger.
