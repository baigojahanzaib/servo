# Inc-228 — animated-image windowed upload implementation state

Implementation successor entry for inc-221/222. This file is deliberately banked
early as compaction-resistant state; validation results are appended when measured.

## Implemented shape

- Animated RGBA/BGRA images no longer upload the historical all-frames decoded
  buffer to WebRender. Uploads copy a deterministic 16-frame window containing
  the active frame (`ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES`).
- Descriptor offsets are rebased relative to the current upload window. Within a
  window the existing cheap `UpdateImageForAnimation` descriptor-only path is kept.
- Crossing a window boundary sends a data-bearing `UpdateImage` for the same key.
  The painter treats an existing animation-cache key as animated and replaces the
  cached Arc, so the prior window can drop.
- When the net-side full decode has already been evicted, window construction uses
  a streaming re-decode that walks the decoder but retains only the target window;
  earlier frame buffers are dropped one at a time rather than accumulated.
- Animated decoded bytes are now evictable. After windowed upload the net-side
  full decode is dropped immediately; visible animated images are exempt from the
  static-image geometry protection because their WebRender key now owns only the
  bounded window and must not be deleted by byte eviction.
- Static-image behavior is unchanged: static images still upload/share the full
  single-frame buffer and byte eviction still deletes/re-uploads their keys.

## Important invariants / traps

- Do not delete animated image keys during byte eviction. Unlike static images,
  their key no longer references the net-side full decode; deleting the key would
  break the animation without being necessary for memory reclaim.
- Window re-upload must use a copied `Vec`, not `GenericSharedMemory::from_arc_vec`
  of the full decode. Sharing the full Arc recreates the original bomb.
- The first upload is always the window containing frame 0. `ImageAnimationState`
  initializes `uploaded_window_start` to `Some(0)` and only re-uploads when the
  active frame crosses into another fixed 16-frame chunk.
- CPU cost is the explicit tradeoff: after eviction, a later window may require a
  decoder walk from frame 0. The streaming implementation bounds memory but not CPU.
- Multiple independently-clocked nodes sharing one image key were already mutually
  conflicting in the old offset-only design; windowed upload does not worsen that
  structurally, but shared-image window oscillation remains a potential refinement.

## Validation plan

1. Release-build feather shell with `LIBCLANG_PATH=/usr/lib/llvm-14/lib` and
   `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always` on this fresh VM.
2. Probe `/home/ubuntu/wltest/giftest.html` with a 200-frame 1024x768 GIF.
   Pre-fix reference from inc-221: RSS ~999MB vs blank baseline ~257MB.
   Success target: roughly ~300-350MB after the first window and no return toward
   ~1GB across loop boundaries.
3. Verify animation still advances visually across at least one 16-frame boundary
   and across loop wraparound.
4. Re-run inc-222 DOM-removal probe. Expected residual is now bounded to the
   current uploaded window plus encoded bytes, not the full all-frames buffer;
   complete key reclamation remains a separate defect if it still persists.

## Current implementation status

Code edited on branch `devin/inc-228-animated-image-window`; compile validation
is in progress on the fresh Linux VM. No measurement has been recorded yet.
