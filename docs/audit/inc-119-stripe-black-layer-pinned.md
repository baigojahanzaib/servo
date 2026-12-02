# Audit increment 119 — stripe black-region mechanism zone pinned

**Date**: 2026-12-03 (windows session). **Status**: dig state banked — suspect zone narrowed to webgl-canvas compositing in transformed containers.

## Evidence

Post-gradient-fix capture: stripe hero's colorful gradient stripes now paint (partial improvement), but the black region with crisp diagonal edge persists. Element enumeration over the hero:

- `CANVAS.single-wave__canvas` — 1393×643 canvas positioned exactly over the black region (at 253,36), 2d-transformed
- `DIV.single-wave__static` — 1392×975 transformed sibling

Stripe's signature hero wave is a canvas element (almost certainly WebGL — the wave is a GPU shader effect) inside a transformed/skewed container. The crisp diagonal edge matches the container's transform boundary.

## Suspect zone (narrowed)

Earlier eliminations: basic 2D canvas paint works, basic WebGL clear paints, blend modes pixel-perfect, video paint works. Remaining precise suspects:

1. **WebGL content compositing when the canvas is in a transformed/3d-composited container** — the basic webgl test was untransformed; stripe's is inside transformed layers.
2. **WebGL feature completeness** — the wave shader may use WebGL features servo's implementation lacks (the canvas then renders black/empty).
3. preserveDrawingBuffer/antialias context-attribute handling differences.

Discriminating next probe: a transformed webgl canvas minimal repro (cheap), then shader-feature analysis if that passes.

## Honest impact assessment

Single-site-visible so far (stripe hero); the defect-8 family's other instances were video-adjacent and are separately explained. This dig is now deep in webgl-compositing internals — architectural-scale continuation.
