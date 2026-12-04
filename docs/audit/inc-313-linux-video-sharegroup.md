# inc-313: Linux GL video requires same-display context sharing

## Baseline evidence

The generated local H.264 fixture (`/home/ubuntu/wltest/present-test-nocontrols.html`)
decodes and advances normally through `gl-zero-copy`, but its 640x360 video
rectangle contains no video pixels. An extracted ffmpeg frame at t=17s is
colorful testsrc2 bars, so the source content is not white.

This is not a controls/layout artifact: the no-controls fixture shows the same
empty video rectangle on a gray body.

## Mechanism

Linux compositing contexts were explicitly excluded from the process-wide
GL sharegroup in `SurfmanRenderingContext::new` because sharing with the
original independent anchor failed with BadContext. That failure has a more
specific cause: EGL object sharing is scoped to one `EGLDisplay`, while the
anchor opened a second X11 connection/EGLDisplay. The compositing contexts
for a webview already clone the same surfman connection, so a same-connection
anchor can validly share with all of them.

Zero-copy video frames are textures created in the media/GStreamer context
but sampled by WebRender in paint-thread contexts. Without a shared object
namespace the texture id is invalid where WebRender samples it. This exactly
explains decode-progress-plus-empty-video.

## Change

Create the share anchor against the caller's existing surfman connection and
adapter on Linux, rather than against a fresh independent connection. Linux
compositing contexts therefore join one sharegroup without changing macOS or
Windows behavior.

A paired Feather shell change uses a media-dedicated EGL context in the main
context's share group rather than passing the live compositor context to
RenderUnix. That addresses the separate single-thread GL currency violation;
both changes are required for a clean Linux zero-copy architecture.

## Validation

Exact combined release-build validation:

- `cargo check -p servo --lib` passes with the Servo change.
- Feather release build passes with the paired shell change.
- `/home/ubuntu/wltest/inc313-combo.png` shows the generated H.264 testsrc2
  video visibly compositing with correct color bars and motion geometry.
- The same run logs `gl-zero-copy`, creates the Linux media-dedicated shared
  EGL context, and has zero panics/criticals/BadContext failures.
- Present cadence remains in the post-inc-312 range (25.6ms average in the
  short startup-inclusive run), so making video visible did not reintroduce
  the duplicate-present burst.

Control evidence: the paired Feather context change without the Servo
sharegroup change produced a black rectangle (`inc313-featheronly.png`) rather
than visible video, confirming that context currency alone was insufficient;
namespace sharing is the decisive missing piece.
