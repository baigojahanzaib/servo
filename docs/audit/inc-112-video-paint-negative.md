# Audit increment 112 — video-element paint negative (defect-8 final narrowing)

**Date**: 2026-12-03 (windows session). **Status**: video-element black-frame suspect eliminated for the basic case.

## Probe

`work/idbtest/videoblacktest.html` — mp4 autoplay muted loop over a saturated green body background with a yellow sentinel below. Result: Big Buck Bunny frames paint correctly in the video element; no black rectangles anywhere.

## Significance

Third consecutive negative in the defect-8 black-paint family narrowing (canvas 2D, WebGL, video — all eliminated, inc-111 + this). The family's remaining suspect space is now confined to:

1. **Overlay compositing paths** — blend modes, filters, or 3D-transform compositing of pointer-events-none overlay elements.
2. **GPU compositing-path gaps** — layer configuration mis-compositing in the D3D11/ANGLE surface path under specific multi-layer conditions.

Both are deep architectural investigation arcs. The narrowing means any future defect-8 dig goes directly to compositing rather than re-testing paint paths — significant wasted-effort elimination.
