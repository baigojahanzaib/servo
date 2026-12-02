# inc-104 — clip-path: polygon() implemented and verified; correction chain documented

Date: 2026-12-02. Lane: windows. Status: FEATURE LANDED pending merge of rasterizer PR.

## What ships

`clip-path: polygon()` — entirely unimplemented in servo before this arc — now clips
correctly end-to-end. Verified on a release binary:

- px-coordinate polygon: exact right-triangle silhouette (diagonal hypotenuse pixel-crisp)
- percentage coordinates: correct centered triangle
- degenerate zero-area polygons: correctly invisible (fast path from #428 preserved)
- ebay.com in the wild: zero regression — skip-link artifact remains fixed, live-streaming hero intact

## The correction chain (important for the symptom index)

1. inc-97 correctly catalogued: polygon/path clipping entirely unimplemented (clip.rs no-op).
2. inc-103 design claimed webrender implements polygon clipping end-to-end — **WRONG**.
   The interner, hit-test, and display-item machinery exist, but `polygon_handle` is
   consumed by ZERO rendering paths in webrender 0.70: the rasterization half was never
   written (or was stripped with the Firefox-era clip-masking overhaul). First
   implementation verified as full squares — the polygon was silently ignored.
3. Final design: the image-mask half IS fully implemented (alpha-sampled in the quad-mask
   path), so layout rasterizes the polygon itself — scanline nonzero/evenodd coverage fill
   into an RGBA bitmap, uploaded per-clip via the image cache, referenced by an image-mask
   clip with empty points. ~115 lines total.

## Implementation notes for future work

- Rasterization is CSS-pixel resolution (no device-pixel-ratio scaling, no anti-aliasing).
  Edges are crisp but not smoothed; HiDPI/zoom refinement is a documented follow-up, low priority.
- Each polygon clip uploads one texture. Pages with heavy polygon-clip usage could cache
  by point-hash; not yet needed.
- `path()`/`shape()` clip-path values remain unimplemented — they need SVG path flattening
  (lyon or similar) feeding the same rasterizer. The infrastructure is now in place.
- Dead field `polygon_mask_key` remains in ImageCacheStore from the superseded first
  implementation — cosmetic cleanup.

## Symptom index update

- symptom: decorative polygon clipping absent -> FIXED (this arc): layout scanline
  rasterization + image-mask clips; path()/shape() still open.
