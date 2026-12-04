# inc-306 — GL video frames did not invalidate compositing

## Mechanism

In the GL zero-copy path, video frames are external textures whose image key
and texture handle stay the same while their contents change. Steady-state
`MediaFrameRenderer::render` therefore sent no `UpdateImage` operation: the
image update batch was empty. `Painter::update_images` only generated a new
frame for concrete image content updates, so compositing did not learn that
the texture contents had changed.

The result was that decoded video advanced but visible compositing depended
on unrelated input/layout damage. Local pre-fix present profiling during
YouTube playback had only 126 redraws in about 70 seconds:

```text
frame-interval n=126 avg=512.9ms max=60825ms
```

This is a direct mechanism for the real-hardware report that YouTube playback
and hover interactions felt laggy: the video pipeline was alive, but frames
were not being presented at video cadence.

## Fix

Added `ImageUpdate::ExternalImageUpdated(ImageKey)`. It performs no
WebRender resource transaction; the paint thread treats it as image content
invalidation and generates the frame that samples the changed external
texture. `MediaFrameRenderer` sends it for each steady-state GL video frame
and with the first external image registration.

## Validation

Exact-commit release validation, YouTube watch page on Xvfb for 50 seconds:

- `gl-zero-copy` active;
- zero matroska corruption, GStreamer criticals, or panics;
- media samples reached approximately 48 seconds video / 48 seconds audio;
- present profiling was continuous rather than input-dependent:

```text
frame-interval n≈216 per 5s avg=17.5–17.7ms max≈20–21ms
swap-present avg≈3.9ms
```

Automatic metrics telemetry wrote matching `presentprof` JSON events.

## Scope

This fixes compositor invalidation, not every possible startup or input stall.
It is strong mechanism evidence for the YouTube visible-lag class and should
be verified on real hardware with the automatic `presentprof` telemetry.
