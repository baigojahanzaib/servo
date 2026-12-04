# inc-312: async paint notifications must mean consumable frames

## Baseline evidence

`/home/ubuntu/wltest/present-test.html` plays a generated 640x360 30fps H.264
video locally. Exact pre-change run `/home/ubuntu/wltest/inc312-localvideo.log`:

- `gl-zero-copy`
- decode/genframe instrumentation reached n=811 in about 27s (~30fps)
- decode-frame and genframe counts advance together: one WebRender frame per
  decoded video frame, not double generation at paint level
- presentprof frame interval average 17.5–17.8ms (~56fps)
- swap-present average 3.7–4.1ms

Thus the shell presents roughly twice per decoded frame. On real hardware this
wastes UI-thread/GPU-present budget during video playback and can contribute to
laggy hover/input even though compositor frame generation itself is correct.

## Mechanism

In async paint-thread mode, content invalidation first means that rasterization
should start, not that a consumable paint-thread surface exists. Before this
change, the embedder was notified from generic `needs_repaint()` state. Feather
then painted and presented the parked previous frame, after which
`PaintThreadFrameReady` caused a second notification and a second present with
the new frame. That produces the measured ~2x present cadence while WebRender
frame generation remains correctly locked to decode cadence.

Simply suppressing the early notification is insufficient: async rasterization
was previously launched only as a side effect of embedder-driven paint, so no
paint-thread frame ever became ready. The correct ordering is:

1. WebRender publishes the scene (`handle_new_webrender_frame_ready`).
2. Servo starts asynchronous paint-thread rasterization immediately.
3. When the paint thread completes, Servo notifies the embedder.
4. The embedder paints/presents the now-consumable frame.

Starting rasterization before WebRender publication is wrong: an intermediate
implementation that launched from `perform_updates` risked missing the initial
external-image resource update. A control later showed direct-MP4 video is
invisible even without this patch on the local software-GL path, so that
fixture cannot validate video visibility; the publication ordering is still
the architecturally correct one.

## Change

- Extract async raster launch into `kick_off_async_render`.
- Call it from `handle_new_webrender_frame_ready`, after WebRender publication.
- In async paint-thread mode, `webviews_needing_repaint` exposes only
  `PaintThreadFrameReady` to the embedder.
- Synchronous/direct rendering keeps the previous generic notification logic.

Internal repaint scheduling is unchanged; this affects when rasterization is
kicked off and when the embedder is told a consumable frame exists.

## Validation

- `LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --lib` passes.
- Exact release-build validation on the local 30fps fixture:
  - pre-change `/home/ubuntu/wltest/inc312-control.log`: frame interval
    17.6–17.7ms, swap 3.8–3.9ms;
  - post-change `/home/ubuntu/wltest/inc312-final.log`: frame interval
    26.8–27.0ms, swap 3.3–3.4ms, zero panics.
- This removes roughly one third of video-present wakeups and reduces total
  swap time proportionally. The residual ~27ms cadence is not necessarily a
  defect: the fixture has playing media controls/timing activity and other
  repaint sources.
- Direct-MP4 video is invisible even in the clean control build on the local
  software-GL path (`/home/ubuntu/wltest/inc312-control.png`), so that defect
  is explicitly pre-existing and not caused by this change. Video visibility
  on real GPU hardware still requires Windows-lane verification.
