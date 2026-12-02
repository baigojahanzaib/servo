# inc-103 — polygon clip-path implementation design (webrender supports it natively)

Date: 2026-12-02. Lane: windows. Status: DESIGN BANKED, implementation not yet started.

## Key discovery

webrender 0.70.1 **already implements arbitrary polygon clipping end-to-end** —
the gap is purely that servo never emits the display item. No webrender changes needed.

## The mechanism (all verified in webrender source)

`webrender_api::DisplayListBuilder::define_clip_image_mask(spatial_id, image_mask, points, fill_rule)`
(webrender_api-0.70.0/src/display_list.rs:1703):

- `points: &[LayoutPoint]` — when >= 3 points are supplied, webrender interns a
  `PolygonKey` with the points + fill rule (scene_building.rs:2837) and the clip
  becomes `ClipItemKeyKind::ImageMask(image, polygon_handle)` (clip.rs:1782).
- The clip renders through the standard clip-mask path: image coverage AND polygon
  coverage intersected. The polygon test itself is exact (`polygon_contains_point`
  clip.rs:2138, winding/evenodd per fill rule).
- `ImageMask { image: ImageKey, rect: LayoutRect }` — the image IS sampled by the
  clip shader (batch.rs BrushBatchKind::Image), so a pure-polygon clip needs the
  image to be a fully-opaque white pixel: white-everywhere ∩ polygon = polygon.

## Implementation plan for servo

1. **One-time white image**: upload a 1×1 opaque white image (RGBA) to webrender at
   compositor/display-list-init time, keep the ImageKey globally. Investigate how
   servo currently uploads images (image cache -> webrender) for the exact API;
   `resources` update with `add_image`.
2. **In clip.rs polygon arm** (replacing the degenerate-only logic from #428):
   - resolve each `PolygonCoord` against layout_rect width/height (Length::new +
     `.resolve().px()` — same as circle arm), produce absolute LayoutPoints
     (offset by layout_rect origin)
   - compute bbox -> the ImageMask rect
   - if bbox degenerate: keep the zero-size rect clip fast path (already shipped)
   - else: `wr.define_clip_image_mask(spatial_id, ImageMask{white_key, bbox}, points, fill_rule)`
   - stylo fill rule maps directly to webrender FillRule (both have nonzero/evenodd)
3. **Clip chain integration**: the existing `Clip` struct/add() path in clip.rs
   handles rect clips; the polygon path needs a parallel branch in the same file —
   study how add() wires parent_clip_id/scroll_node (display_list/mod.rs:508-530).
4. **PathOrShape** (`path()`) remains unimplemented — separate arc (SVG path
   flattening to polygon points is possible later via lyon or similar).

## Test plan

- cliptest2.html triangle: visible region correct, outside clipped
- ebay skip-links stay hidden (regression: degenerate fast path)
- fill-rule evenodd vs nonzero with self-intersecting polygon
- percentage + px mixed coordinates
- wild verification: editorial sites using decorative polygon clips

## Cost estimate

100-200 lines in servo, no webrender patch needed. Main uncertainty: the white-image
upload API details (servo's resource update path). Single-session implementation
with verification.

## Upload-path details (found post-design)

Image uploads flow through `ImageUpdate::AddImage(key, descriptor, data, is_animated)`
messages per-painter, applied in components/paint/painter.rs:1871 via
`txn.add_image(key, desc, data, None)`. ImageKeys are generated per-painter through
the paint/shared image-update machinery (canvas_data.rs and net/image_cache.rs are
the reference producers). Implementation consequence: the white mask image cannot be
a single global upload — it must be uploaded per-painter (or per-webrender-instance)
through the same ImageUpdate channel, coordinated so the key exists before the first
polygon clip references it. Simplest correct shape: a dedicated well-known key
uploaded at painter initialization (first transaction), constant key value if the
key namespace allows, else stored on the painter/layout state and threaded into
display-list building.

## Correction/refinement: key namespace is compositor-global

ImageKeys are allocated centrally through the compositor channel
(`generate_image_key_blocking(webview_id)`, net/image_cache.rs:1426/2003) — the
namespace is global to the webrender instance, NOT per-painter. This simplifies
implementation: generate one key + upload a 1×1 opaque white image once
(painter/compositor init, first resource transaction), store the key where layout
display-list building can reach it, reference it from every polygon mask clip.

## Final plumbing trace (implementation-ready)

- `DisplayListBuilder` (display_list/mod.rs:100) already carries
  `image_resolver: Arc<ImageResolver>` — the natural access point for the mask key.
- `ImageResolver` (layout/context.rs:117) holds `image_cache: Arc<dyn ImageCache>`.
- Key generation exists: `generate_image_key_blocking(webview_id)` on the paint
  channel (shared/paint/lib.rs:637); the net image cache already uses it internally
  (net/image_cache.rs:1426) — so keys are reachable through the image cache trait
  object layout already owns.
- Upload mechanism: `ImageUpdate::AddImage(key, descriptor, data, is_animated)`
  applied in painter.rs:1871 — same channel rasterized images use.

## Concrete implementation shape

1. Add a lazily-initialized `polygon_mask_key: OnceCell<Option<ImageKey>>` to
   ImageResolver (or a small helper): on first polygon clip, generate key via the
   image cache's key-generation path + queue the 1×1 white RGBA AddImage update
   through the same image-update flow the cache uses.
2. clip.rs polygon arm: resolve coords to absolute LayoutPoints, compute bbox,
   degenerate -> existing zero-rect fast path, else
   `wr.define_clip_image_mask(spatial_id, ImageMask{image: white_key, rect: bbox}, &points, fill_rule)`.
3. The Clip struct/add() path is rect-only — the polygon branch needs to add the
   clip into the same chain structure (study display_list/mod.rs:508-530 chain
   wiring; define_clip_image_mask returns a ClipId usable in define_clip_chain
   identically to rect clips).

Remaining uncertainty: exact ImageCache trait method for ad-hoc key generation +
upload from layout context (the trait surface may need one small addition — the
implementing type in net/ already has every primitive).
