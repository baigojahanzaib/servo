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

`MediaFrameRenderer` now forwards `Lock`, `Unlock`, and `PlayerId` messages
from the `GenericCallback` to a small process-wide `GLPlayerHandler` worker
thread. The callback itself only enqueues work and returns. This avoids both
bad couplings:

- the original script-task queue made compositing wait behind script/GC;
- direct handling in the callback could block the process-wide router thread,
  which is unsafe because frame rendering can wait for router-delivered image
  key replies while holding the renderer mutex.

The renderer state is protected by `Arc<Mutex>`, and `FrameHolder`/`VideoFrame`
contain no DOM or GC objects. The worker preserves lock/unlock ordering. A
lock with no live renderer or frame still replies with the default texture
and zero size; dropping that reply can deadlock WebRender during teardown.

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
