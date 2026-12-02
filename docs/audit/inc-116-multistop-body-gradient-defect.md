# Audit increment 116 — multi-stop body gradient fails to paint (mechanism-level defect)

**Date**: 2026-12-03 (windows session). **Status**: CONFIRMED DEFECT, reproducible, clean bisect — repair dig pending.

## The defect

`linear-gradient` with **4+ color stops applied to the body element does not paint at all** — the page renders pure white. Reproduced twice with pixel-exact sampling (`work/idbtest/gradienttest2.html`: `body{background:linear-gradient(45deg,red,blue,green,yellow)}` → all samples (255,255,255)).

## Bisect matrix (all 45deg linear)

| target | stops | result |
|---|---|---|
| body | 2 (red,blue) | paints — but with banding/stripe artifacts (secondary anomaly) |
| body | 3 (red,blue,green) | paints |
| body | 4 (red,blue,green,yellow) | **WHITE — does not paint** |
| div 600×200 | 4 | paints |
| div | 3/5 | paints |

## Significance

1. **Unifying hypothesis for the black/missing-paint defect family**: stripe.com's hero — the live defect-8 instance — uses complex multi-stop gradient backgrounds. If multi-stop gradients on propagated/large surfaces fail to paint, hero regions render as bare white/black exactly as observed. This is the first positive mechanism lead after five eliminations (canvas 2D, WebGL, video, blend modes, blur).
2. The body-vs-div discrimination points at the **canvas background propagation path**: webrender pre-renders many-stop gradients into cached bitmap tiles; the propagation of the body background to the root/canvas likely mishandles that representation. Narrow suspect zone: `components/layout/display_list/` gradient conversion + the root background propagation code.
3. Secondary anomaly catalogued: 2-stop body gradient shows banding (gradient tiling/repetition instead of single extension) — possibly related gradient-geometry miscalculation.

## Repro files

`work/idbtest/gradienttest2.html` (failing), `gradienttest.html`/`gradienttest3.html` (bisect matrix).
