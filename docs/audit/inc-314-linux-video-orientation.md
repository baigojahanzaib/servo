# inc-314: Linux GL video texture orientation

## Evidence

After inc-313 made zero-copy video visible, the generated H.264 fixture showed
correct colors but inverted vertical orientation. Source frame 8 has its
timestamp in the top-left and its diagonal descending left-to-right; the
browser had the timestamp bottom-left and the diagonal ascending.

## Mechanism

`WebRenderExternalImageHandlers` historically returns media textures with a
v-inverted `TexelRect`. That convention matches the macOS import/conversion
path because its conversion shader was deliberately written to compensate for
it. Linux GStreamer glupload textures already use WebRender's top-down texel
orientation, so applying the historical inversion flipped every Linux GL video
frame vertically.

## Change

Use an unflipped media `TexelRect` on Linux only. Other platforms retain the
historical inverted rect because their conversion shaders/pipelines were
validated against it.

## Validation

Exact release build including inc-313 plus this change:

- `/home/ubuntu/wltest/inc314-orientation.png` shows the timestamp at the
  top-left and the diagonal descending left-to-right, matching the ffmpeg
  source frame orientation.
- Playback uses `gl-zero-copy`; zero panics/criticals in the run.
- `cargo check -p servo --lib` passes.
