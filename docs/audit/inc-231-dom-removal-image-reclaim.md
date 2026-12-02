# Increment 231 — DOM-removal animated-image reclamation

## Baseline after inc-228

With the merged 16-frame windowed animated-image upload fix, the
`gifnav.html` probe (200x1024x768-frame GIF removed at t+6s) still showed no
post-removal reclamation on Xvfb `:99`:

- t+5s RSS 377.6MB
- t+10s RSS 377.8MB
- t+20s RSS 377.6MB
- t+35s RSS 377.6MB

The absolute RSS is much lower than inc-222's pre-windowed ~1GB probe, but the
flat post-removal line confirms the independent lifetime defect remains: the
resident WebRender image window is tied to the cache-lifetime `RasterImage`,
not to the existence of a rendered animated-image consumer.

## Mechanism being implemented

`Node::unbind_from_tree` already calls
`Document::cancel_animations_for_node`, and that path removes the node from
`AnimationManager`'s `animating_images` map. The missing piece was downstream:
nothing used that removal to retire the WebRender image key.

Implementation shape:

1. `AnimatingImages::remove` returns the removed `Arc<RasterImage>`.
2. `AnimationManager::cancel_animations_for_node` checks whether any remaining
   animation state still references the same `ImageKey`; if not, it returns
   that key as unreferenced. The post-reflow cleanup path uses the same check
   for animated images that stop being rendered without DOM removal (for
   example `display:none`).
3. `Document`/post-reflow animation cleanup forwards the key to the image cache through a new
   `release_unreferenced_animated_image` cache method.
4. The cache verifies that the key belongs to a cached animated raster image,
   sends `ImageUpdate::DeleteImage`, records the key in
   `evicted_upload_keys`, and removes its stale geometry record.

The cache entry itself is intentionally retained. Reusing
`evicted_upload_keys` preserves the existing re-upload invariant: if the same
image is inserted again or otherwise read from the cache for rendering, the
normal cache-read/scroll re-upload path can recreate the same WebRender key.

## Correctness constraints

- Do not structurally evict the cached image: HTTP/cache semantics and reload
  behavior are independent of WebRender resource lifetime.
- Do not delete static-image keys here; static images already have the
  memory-pressure eviction unit and their display lifetime is not represented
  by `animating_images`.
- Multiple nodes sharing one image must not delete the key until the final
  animation consumer is removed.
- Re-insertion must re-upload rather than requiring a new image key, because
  `RasterImage::id` is stable and display lists are built around that stable
  association.

Validation pending: rebuild release binary, rerun `gifnav.html`, and compare
post-removal RSS with the flat 377.6MB baseline above.
