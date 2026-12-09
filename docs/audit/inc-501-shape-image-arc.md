# inc-501 — shape-outside image contour arc decomposition

**Status**: scoping complete, implementation not started. Entry document for the
shape-image arc, the final major css-shapes block. Written 2026-12-09 after the
supported-shapes arc completed (PRs servo#1201-#1210).

## Inventory

`tests/wpt/tests/css/css-shapes/shape-outside/shape-image/`:
- 31 `shape-image-0xx.html` files — `shape-outside: url(...)` with PNG/SVG
  data-URI images (support/ has `left-half-rectangle-20/70.png/svg` — simple
  half-alpha rectangles, plus animated.gif). Covers: basic alpha wrapping,
  `shape-image-threshold` variants (003/004/005: 0.3/0.6/0.8), shape-margin
  interaction, reference-box variants, vertical writing modes (deferred —
  blocked on engine vertical layout, see below).
- 22 gradient files — `shape-outside: linear-gradient(...)` — gradients ARE
  images for shape-outside; alpha derives from the gradient color stops.
- Adjacent dirs: `shape-box/` (reference-box without shapes — may already
  pass), `formatting-context/`, `values/` (parsing — may already pass after
  the shape() enablement).

## What already exists

- `ShapeOutside::Image(Image)` in stylo computed types — parsing complete.
- `shape-image-threshold` longhand exists in stylo (longhands.toml line 1936).
- Layout image access path: `LayoutImageCache` — `components/layout/replaced.rs`
  line 373-387 shows the exact pattern: `LayoutImageCacheResult::DataAvailable`
  vs `Pending/LoadError`. Images are synchronously available at layout when
  cached; servo relayouts on image load (standard mechanism).
- The contour consumption machinery is fully general: `ShapeContour` enum in
  `components/layout/flow/shape_outside.rs` with `extents_at` +
  `intrusion_over_block_range` — a new variant plugs in without touching the
  line-placement logic.

## Decomposition (single-concern PRs, anchor-series template)

**PR1 — raster image alpha contours** (the core, ~31 files):
1. In `register_shape_outside_contour` (float.rs ~1205), handle
   `ShapeOutside::Image`: resolve the computed `Image` to pixels via
   LayoutImageCache (replaced.rs pattern). For `Pending`, fall back to no
   contour this pass (relayout-on-load covers it — VERIFY this assumption
   early with a probe test; if relayout doesn't trigger, that's its own dig).
2. Extract per-scanline alpha extents: iterate pixel rows; for each row,
   first/last pixel with alpha >= `shape-image-threshold` (default 0.0 —
   spec: initial value 0.0 means any non-transparent pixel). Store as
   `ShapeContour::AlphaRows { rows: Vec<(min,max)>, origin, pixel_scale }`.
3. Position per css-shapes: the image is drawn at its intrinsic size in the
   reference box (top-left aligned?? — VERIFY against spec: shape-outside
   images use the same positioning as `clip-path`?? — check css-shapes-1 §3:
   "the shape is extracted and computed from the alpha channel... the image
   is sized and positioned as for object-fit?? — VERIFY — likely: intrinsic
   size, aligned to the reference box origin"). The spec text must be fetched
   and quoted in the PR like the clipping rule was.
4. `extents_at`/`intrusion_over_block_range` for AlphaRows: row lookup with
   the same conservative max-over-range pattern as the polygon slab logic.
5. svg vector images: `VectorImage` — needs rasterization. Check whether
   servo's display pipeline exposes rasterized vector images; if not,
   honest negative for .svg test files (~half the support images have svg
   variants — CHECK which tests use which).

**PR2 — gradient contours** (22 files): gradients have no decode step but
need rasterization or analytic evaluation. Pragmatic path: rasterize the
gradient into a small offscreen buffer at intrinsic/explicit size via the
existing display gradient machinery, then reuse the AlphaRows extraction.
Alternative cheaper path for linear gradients: analytic alpha evaluation —
the tests use simple two/three-stop linear gradients; alpha as a function
of position is a linear interpolation — computable in closed form. Decide
by test inventory inspection (most gradient tests look analytically
tractable).

**PR3 — shape-margin for alpha contours**: margin expansion of alpha shapes
per spec uses a dilation operation (the spec references expanding the shape
outward — simplest correct: per-row expand min/max by margin horizontally
AND extend vertical influence by margin rows — approximate dilation;
verify against the exact-fit integer test design).

## Critical unknowns to resolve first (dig order)

1. ~~Does servo relayout when a shape-outside image finishes loading?~~
   RESOLVED 2026-12-09: yes — `components/layout/context.rs` `get_image`
   documents the mechanism inline: pending images are tracked in
   `pending_images` and "when the image loads it will trigger a reflow
   and/or repaint". The implementation can use this path directly.
2. Spec text for image positioning/sizing within the reference box.
3. Whether VectorImage rasterization is accessible at layout time.

## Out of scope (documented honest negatives)

- Vertical writing modes: `writing-mode` is entirely unsupported in servo
  (pref-gated, and enabling renders vertical content blank — engine-wide
  upstream-scale missing feature, verified 2026-12-09). NOT a shapes item.
- CORS/fetch edge cases in some shape-image files.

## Validation template

Same as supported-shapes arc: `./mach test-wpt --release <dir>`,
isolation-verify any batch-new-fail (the batch-flake pattern is documented —
FAIL lines print twice per test, count via "ran as expected"; flakes
confirmed include circle-016, ellipse-052/054, polygon-007, path-001/002).
