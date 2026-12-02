# inc-232 — animated-image reinsertion crash and re-upload ordering

## Status

Validated on the release build; implementation PR opened as servo#676.

## Validation of the merged inc-231 reclaim path

The merged inc-231 implementation was measured on the release build. The probe
image is removed from the DOM at six seconds.

| probe | t=5s RSS | t=10s RSS | t=20s RSS | t=35s RSS |
|---|---:|---:|---:|---:|
| DOM removal, before inc-231 | 377.6MB | 377.8MB | 377.6MB | 377.6MB |
| DOM removal, after inc-231 | 377.4MB | 329.6MB | 329.0MB | 329.0MB |
| `display:none`, after inc-231 | 364.2MB | 316.9MB | 316.6MB | 316.6MB |

The approximately 48MB drop after DOM removal matches the bounded sixteen-frame
animated upload window for this probe. The larger `display:none` delta includes
layout/rendering state beyond the image upload and is not interpreted as a pure
image-byte count.

## New defect found during correctness validation

The simple removal probes pass, but a remove-then-reinsert probe exposed a real
correctness defect in the first inc-231 implementation:

1. the image animates initially;
2. the element is removed at six seconds;
3. inc-231 deletes the WebRender image key and records it as evicted;
4. the same element object is reinserted at ten seconds;
5. reinsertion can resume layout/animation without performing an image-cache
   read, so `reupload_if_evicted` is never called;
6. animation updates continue to reference the deleted key;
7. `UpdateImageForAnimation` cannot find the painter-side cached bytes, and the
   next data-bearing `UpdateAnimatedImage` reaches WebRender as an update for a
   nonexistent key;
8. WebRender panics with `Attempt to update non-existent image`, after which
   dependent WebRender channels fail and the browser aborts.

This is a mechanism-level lifetime bug, not a probe artifact. It affects the
common DOM pattern of moving an element within the document or temporarily
removing and reinserting it.

## Mechanism-level fix

Before emitting animated-frame updates, the animation manager now passes the
currently animated image keys through `ImageCache::reupload_evicted_images`.
The image cache already has the correct re-upload machinery: it re-decodes or
re-materializes the bounded first window, re-adds the same WebRender key, and
removes the key from `evicted_upload_keys`.

This is intentionally keyed by actual animation consumers rather than by cache
entries. A cache entry can outlive every rendered consumer; consumer visibility
is the correct lifetime boundary for the large animated upload.

`reupload_evicted_images` now filters the requested keys against
`evicted_upload_keys` before building its reverse cache index. This avoids a
full completed-load scan on every animation tick when unrelated offscreen images
remain evicted.

## Validation results

Release-build validation passes:

- Remove at 6s and never reinsert: 363.9MB RSS at 5s, then 316.0MB at 10s.
  The upload memory is reclaimed and the browser remains alive.
- Remove at 6s and reinsert at 10s: at 16s the browser was still alive at
  378MB RSS, the captured image region had 167 distinct colors, and the log
  contains both `released unreferenced animated image key` and
  `re-uploaded image key` with no WebRender missing-key errors or panic.
- Ordinary continuous animation: the controlled 40-frame color probe displayed
  frames 5, 9, 13, 18, 22, 26, 30, and 34 at t=3..17s. Both window-boundary
  uploads reached the painter, so the inc-228 animation-window behavior remains
  intact.

The reinserted-image RSS is intentionally higher than the permanently removed
case because the image is visible and animating again at capture time.
