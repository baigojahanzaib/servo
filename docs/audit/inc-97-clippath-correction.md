# Audit increment 97 — CORRECTION: polygon and path clip-paths are entirely unimplemented, not just degenerate cases

Windows lane, 2026-12-02. Corrects inc-96.

## Correction

inc-96 concluded degenerate polygons specifically fail while "normal polygons clip correctly" — the control reading was wrong (re-examination of the capture: the half-clip red box paints full-width, same as the no-clip control). The truth is stronger and simpler: **`components/layout/display_list/clip.rs` matches `BasicShape::Polygon(_) | BasicShape::PathOrShape(_) => None`** — polygon and path clip-paths are entirely unimplemented; every polygon/path clip-path is a no-op. `circle`/`ellipse`/`rect`/`inset` shapes ARE implemented (add_for_basic_shape handles them).

## Impact restated

Any site using `clip-path: polygon(...)` — including the zero-area visually-hidden pattern (ebay confirmed) and decorative clipping (heroes, angled sections, masks — common in modern marketing/editorial design) — renders unclipped. This is a broader cosmetic-conformance gap than inc-96 stated, and the repair is feature-scale: arbitrary polygon clipping needs mask-based clipping in the webrender display-list path (native webrender clips only cover rect/rounded-rect/ellipse families). Not a quick fix; catalogued with exact code location for whoever picks it up.

## Symptom index

- symptom: ANY clip-path polygon/path not applying → unimplemented feature (clip.rs, this entry), not a parsing or degenerate-case bug. circle/ellipse/inset DO work — check shape type before digging.
