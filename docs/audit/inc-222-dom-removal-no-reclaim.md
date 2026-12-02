# Inc-222 — removing an animated image from the DOM does not reclaim its memory

## Measurement (release build)
Probe `/tmp/wltest/gifnav.html`: loads biganim.gif (200 frames × 1024×768), then
`img.remove()` at t+6s. RSS: t+5s = 1036 MB, t+11s = 1036 MB, t+31s = 1009 MB.
**No meaningful reclaim 25 seconds after the image leaves the DOM entirely.**
Blank baseline is 257 MB; ~750 MB stays resident with zero references in the page.

## Significance
Independent second retention defect, separable from the windowed-upload fix in inc-221:
even a perfect bounded-window upload does not help if image keys/buffers outlive their
displaying elements. WebRender image keys for animated images appear to be never deleted
when the displaying node is removed (no plumbing observed from DOM removal → key deletion;
`image.id` key lifetime is bound to something other than display lifetime).

## Dig entry points
- Where image keys are deleted: grep `delete_image` in components/net/image_cache.rs and
  components/paint — check whether any path fires on DOM node removal or pipeline teardown.
- The animation manager's `animating_images` node map: does node removal unregister the
  animation state? If the state holds the RasterImage Arc, the pin alone keeps the
  net-side copy alive regardless of WR.
- Test fixture: `/tmp/wltest/gifnav.html`, server port 9421.
