# Audit increment 96 — ebay skip-link artifact root-caused: zero-area clip-path polygons don't clip (conformance defect)

Windows lane, 2026-12-02. Evidence: `inc96-degenerate-clip.png` (minimal repro).

## Root cause chain

inc-81 catalogued ebay's visible "skip to content" overlap artifact. Live probe of the element: ebay hides it with `clip-path: polygon(0px 0px, 0px 0px)` — a **degenerate zero-area polygon**, a widespread modern visually-hidden variant. Minimal repro decisive: both 2-point and collapsed 3-point zero-area polygons render fully visible in servo (text paints unclipped), while a non-degenerate control polygon clips correctly. In chrome/firefox a zero-area polygon clips everything (no point is inside empty coverage).

## Defect statement

servo treats degenerate/empty clip-path polygons as no-clip instead of clip-everything. Narrow conformance defect in the clip-path → clipping pipeline (likely the degenerate path is dropped as invalid somewhere in display-list/webrender clip construction, falling back to unclipped). Impact: sites using the zero-area-polygon visually-hidden pattern (ebay confirmed; the pattern circulates in accessibility snippets) render hidden content visible — cosmetic but high-visibility when it hits, and it corrupts the visual polish of major properties.

## Symptom index

- symptom: visually-hidden content visible despite clip-path in computed style → check for degenerate/zero-area polygon; servo's zero-area polygons don't clip (this entry). Normal polygons verified clipping correctly — the defect is specific to empty coverage.
