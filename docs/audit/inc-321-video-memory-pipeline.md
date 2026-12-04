# inc-321: video memory pipeline attribution

## Question

After the inc-320 correction, direct progressive 1080p video is stable but
large locally. This increment checks whether visible GStreamer queues explain
that memory, or whether the cost is in decode/GL backing that llvmpipe makes
process-resident.

## Pipeline evidence

`GST_DEBUG_DUMP_DOT_DIR` graph for `present-test-1080.mp4` while playing:

- demux/output compressed `multiqueue0`: video branch 23 buffers / 178182
  bytes, audio branch 3 buffers / 569 bytes;
- raw-video `vqueue`: `max-size-buffers=3`;
- final video appsink inside `servo-media-vsink`: `max-buffers=3`;
- video path: avdec_h264 I420 -> raw-video queue -> glupload (`GLMemory` I420)
  -> glcolorconvert (`GLMemory` RGBA) -> appsink.

Thus normal playback is not hoarding hundreds of megabytes in visible
GStreamer stream queues. The large stable local RSS is instead consistent
with decoder/reference-frame pools plus GL upload/color-conversion backing.
Under llvmpipe that GL backing is ordinary process memory, so the local
1080p measurement is a mechanism comparison aid but not a direct prediction
of real-GPU RSS.

## Separate progressive buffering risk

The playbin/uridecodebin `buffer-size` property is explicitly set to the
legacy `MAX_BUFFER_SIZE` of 500MiB per player. In the same dot graph this
propagates to `queue2` as `max-size-bytes=524288000`, although the fast local
file only occupied 266240 bytes at capture time.

This does not explain the MSE measurements: MSE uses the bounded appsrc
source, and measured normal occupancy there was only about 1.4-4.8MB per
track. It is nevertheless a mechanism-level progressive-network memory risk
worth evaluating separately. Do not treat it as evidence for lowering MSE
caps.

## Refuted hypotheses

- visible demux/decode multiqueue hoarding: refuted for normal direct 1080p
  playback by the byte counts above;
- deep raw-video output queue: refuted by `vqueue max-size-buffers=3`;
- deep final GL appsink queue: refuted by `max-buffers=3`.

## Next steps

Real-memory validation must happen on the target GPU/backend. If progressive
memory is investigated, first measure actual `queue2` occupancy on a throttled
network stream before changing the legacy 500MiB buffer-size policy.
