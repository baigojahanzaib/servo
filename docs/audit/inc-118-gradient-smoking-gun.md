# Audit increment 118 — gradient geometry smoking gun

**Date**: 2026-12-03 (windows session). **Status**: precise mechanism signature captured — completes the empirical picture for the repair dig.

## The smoking gun

`work/idbtest/gradienttest6.html`: `body { background: linear-gradient(to bottom, red, blue) }` with small page content. Pixel-exact column samples x=600, y=100→700: **uniform (228,0,26) at every position** — essentially flat red with a trace of blue. A correct to-bottom gradient must grade from red at top to blue at bottom.

## Mechanism signature

Uniform near-start-color across the entire painting area means the gradient line length is being computed degenerate (near-zero or wrong-axis) for the propagated canvas background — the gradient compresses into a tiny region and the rest of the area shows the clamped/repeated edge color. Consistent with the banding stripes observed in the 2-stop case (tile repetition of a degenerate tile) and the total failure for empty bodies (zero-extent union).

## Unified defect statement (supersedes inc-116/117 framing)

**The propagated canvas (body) background gradient renders with degenerate geometry**: axis length, tile size, or painting-area extent is computed wrong in the root-background path (`visit_box_for_root_background` → `BackgroundPainter` with `painting_area_override` → `background::layout_layer` tile_size = positioning/painting area size). Divs are unaffected because their positioning areas are element-sized and correct. Wild impact: any site using body-propagated gradient backgrounds shows flat/banded/washed-out backgrounds; multi-stop cases may fail entirely. The stripe hero question remains open (its gradients are on sections/divs, which paint) — honest reassessment: this defect is NOT the stripe mechanism, but it is a real spec-compliance defect in its own right on a moderately common pattern.

## Repair dig entry point

`background::layout_layer` (components/layout/display_list/background.rs:169) — trace what positioning_area/painting_area resolve to when the override is active, and what tile_size results; compare against the div path. The union in visit_box_for_root_background (mod.rs:1289) is the input suspect.
