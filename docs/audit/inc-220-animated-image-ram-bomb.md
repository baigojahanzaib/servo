# Inc-220 — RAM bomb root cause: animated images retain every decoded frame forever

## Measurement (release build, probe-controlled)
Single 6 MiB animated GIF (200 frames × 1024×768) on an otherwise blank page:
RSS 999 MB — +740 MB over the about:blank baseline (257 MB). Same-dimension static PNG:
309 MB (+52 MB). 200 frames × 1024×768×4 B ≈ 600 MB decoded — the delta matches full
all-frame retention. github.com carries 21 animated GIFs; its 1.1 GB anonymous RSS is
substantially this class. amazon same. **This is the dominant idle-RAM defect.**

## Mechanism (components/net/image_cache.rs + script animation_manager.rs)
1. At load, animated images decode ALL frames into one contiguous pixel buffer
   (`RasterImage.frames` with byte ranges into shared data).
2. The whole buffer is uploaded ONCE to WebRender as a single image
   (`set_webrender_image_key`, frame 0 descriptor). Frame advance is just
   `descriptor.offset = frame.byte_range.start` — an offset into the retained
   all-frames buffer (animation_manager.rs ~line 357).
3. Memory is therefore retained in at least two copies: net image cache (decoded
   frames) + WebRender texture cache (the uploaded buffer), for as long as the
   image is displayed. GIF frames never expire.
4. The eviction machinery cannot help:
   - structural eviction (`enforce_completed_load_budget`, 128 MiB/pipeline,
     384 MiB global) skips PINNED images — `Arc::strong_count > 1` — and any
     animating image is pinned by the DOM node + animation state;
   - byte eviction (FEATHER_IMGMEM) explicitly notes painting is unaffected
     "for already-uploaded static images (WebRender copy)" — even when net-side
     bytes are dropped, WebRender's copy of the multi-frame buffer persists.
     Nothing evicts WebRender image keys for visible animated images.

## Why this is mechanism-level, not whack-a-mole
Any site with animated images (emoji reactions, promo loops, meme gifs, avatar
animations — pervasive across the modern web) unboundedly multiplies RAM by
total-frame-count × frame-size. A single large gif blows the entire idle-RAM
budget by 5x.

## Fix directions (ranked)
1. **Per-frame incremental upload with bounded retention**: upload frames to
   WebRender on demand as the animation advances (or a few frames ahead), keyed
   individually, and delete/evict frame keys behind the playhead beyond a small
   window. Re-decode or re-upload on loop restart. Bounds RAM to
   window-size × frame-size regardless of frame count. This is the correct fix.
2. **Cap decoded animation size**: if all-frames decoded size exceeds a budget
   (e.g. 32 MiB), either (a) don't animate — show frame 0 statically, or
   (b) drop the image to decode-on-demand frame-by-frame (CPU cost per frame,
   RAM bounded). Cruder but much simpler; matches chrome-class behavior of
   deprioritizing heavy animated content.
3. Evict WebRender copies of animated frames for offscreen/occluded images
   (the occlusion throttle already exists for CPU — same signal).

## Interaction with the idle-CPU arc
Animated images also drive continuous frame production (the animhide/animkill
probes). Fixing retention does not fix CPU; the compositor-animation architecture
verdict in inc-219 stands separately.
