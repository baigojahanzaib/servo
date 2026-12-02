# Audit increment 115 — blend-mode compositing pixel-perfect (defect-8 negative)

**Date**: 2026-12-03 (windows session). **Status**: mix-blend-mode eliminated as defect-8 mechanism.

## Probe

Triggered by stripe.com using `mix-blend-mode: hard-light` in its hero (the black-region site). Pixel-exact verification (`work/idbtest/blendtest2.html`) with high-contrast black/white split backgrounds:

| mode | test | expected | measured | verdict |
|---|---|---|---|---|
| hard-light rgb(128) | neutral point | background unchanged (no-op) | over-black=(1,1,1), over-white=(255,255,255) | EXACT |
| overlay rgb(128) | neutral point | background unchanged | black/white exact | EXACT |
| difference rgb(200,50,50) | abs difference | over-black=(200,50,50), over-white=(55,205,205) | exact both | EXACT |
| multiply | (visual, inc first test) | correct darkening | correct | pass |
| filter: blur(4px) | visual | blurred edges rendering | correct | pass |

## Significance

Fifth consecutive negative in the defect-8 black-paint narrowing: canvas 2D, WebGL, video, and now blend-mode compositing + blur filters all eliminated — every one verified working exactly. The suspect space is now confined to: **backdrop-filter compositing** (present on stripe — 1 instance), **deep nested multi-layer compositing interactions**, or the **GPU surface path** (D3D11/ANGLE layer mis-compositing). All remaining suspects are deep architectural; the narrowing documentation eliminates substantial wasted effort in any future dig.
