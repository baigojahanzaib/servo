# Audit increment 111 — canvas paint negative results (defect-8 family narrowing)

**Date**: 2026-12-03 (windows session). **Status**: two suspects eliminated in the black-paint defect family.

## Probes

- `work/idbtest/canvastest.html` — 2D canvas: red/blue fillRects paint exactly, getImageData readback correct, toDataURL works. **Canvas 2D paint: WORKING.**
- `work/idbtest/webgltest.html` — WebGL canvas: `clearColor(1,0,0)` + clear paints a solid red canvas. **WebGL canvas paint: WORKING.**

## Significance

Following the stripe.com black-region probe (paint originates outside the hit-test stack), the top mechanism suspects in the defect-8 black-paint family were canvas-paint failures. Both eliminated. Remaining suspect classes:

1. **Video elements painting black** — video decode/frame-presentation gaps on specific codecs or states (consistent with several defect-8 observations being video-adjacent).
2. **Overlay elements with complex compositing** — elements excluded from hit-testing (pointer-events:none) whose paint involves blend modes, filters, or 3D-transform compositing paths.
3. **GPU compositing path gaps** — the D3D11/ANGLE surface path mis-compositing specific layer configurations.

Per the symptom-index rule these negatives are mandatory entries: any future defect-8 investigation starts AFTER the canvas elimination.
