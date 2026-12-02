# Audit increment 117 — CORRECTION: body gradient defect is content-dependent, not stop-count

**Date**: 2026-12-03 (windows session). **Status**: corrected mechanism picture — supersedes inc-116's stop-count framing.

## The correction

inc-116 framed the defect as 4+-stop-specific. Control experiment (`work/idbtest/gradienttest5.html`): **empty body with a 3-stop gradient is ALSO pure white**. Re-examining the earlier matrix: every "body paints" case had page content (divs); every "empty body" case is white regardless of stop count. The discriminating variable is **page content / scrollable overflow structure, not stops**.

## Refined mechanism picture

The root-background painting area is computed as `initial_containing_block.union(&scrollable_overflow)` (components/layout/display_list/mod.rs visit_box_for_root_background). Hypothesis: for an empty body the scrollable overflow is degenerate/empty and the union collapses or the resulting painting area is mishandled — nothing paints. With in-flow content the union covers the viewport and painting occurs. Open questions:

1. Why did `backdroptest.html` (absolutely-positioned divs as content) ALSO fail to paint the body gradient? Possibly abspos elements don't contribute to scrollable overflow in this computation path, or a second factor.
2. Whether the painted region in content-present cases is confined to the overflow region rather than the full viewport as the spec requires (the painting area should cover the infinite canvas).

## Significance

The defect is broader and simpler than stop-count: **the propagated body background can fail to paint entirely depending on page structure** — and multi-stop gradient content on real sites (stripe hero etc.) rides on the same propagation path. The dig target narrows to the painting-area union computation and the degenerate-overflow case. Still plausibly the defect-8 unifying mechanism. Repair dig continues from `visit_box_for_root_background` + `scrollable_overflow` computation for degenerate cases.
