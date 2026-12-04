# inc-303 — GL texture locks depended on the script thread

## Mechanism

WebRender's external-image lock path blocks until the media player replies:

1. `GLPlayerExternalImages::lock` sends `GLPlayerMsg::Lock` and waits on
   `lock_channel.recv()`.
2. `GLPlayerThread` forwards the lock to the player's `GenericCallback`.
3. Before this fix, `MediaFrameRenderer::setup` queued that callback as a
   media-element script task.
4. Only after the script thread ran the task did the handler lock the frame
   holder and reply with the texture id.

That made video compositing wait behind unrelated script execution, layout,
GC, and other media-element tasks. On busy video pages this is a direct
mechanism for playback/hover jank even when decoding and GL upload are healthy.

## Fix

`MediaFrameRenderer` now services `Lock`, `Unlock`, and `PlayerId` directly
inside the `GenericCallback`. The renderer state is already protected by
`Arc<Mutex>` and `FrameHolder`/`VideoFrame` contain no DOM or GC objects, so
script-task mediation is unnecessary. `GLPlayerThread` still processes lock
and unlock messages in order.

In multi-process mode the callback executes on the creating process's router
thread rather than the script thread; the work is small and nonblocking, which
matches `GenericCallback`'s contract.

## Validation

Exact-commit release validation on Xvfb, YouTube watch page, 45 seconds:

```text
[video] render path: gl-zero-copy | glsinkbin: true | d3d11decode: false | videotoolbox: false
```

Playback reached approximately 43 seconds of video/media samples. The log had
zero matches for matroska corruption, GStreamer criticals, or panics.

## Scope

This removes a compositor/script-thread coupling. It does not by itself prove
real-hardware YouTube lag is fixed; hardware verification should compare
steady playback cadence, hover latency, and UI-event-pump stall telemetry.
