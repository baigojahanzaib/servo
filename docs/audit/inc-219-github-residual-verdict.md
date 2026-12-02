# Inc-219 — github.com residual burn: VERDICT — real animation + missing compositor-animation architecture

## Question
Post dedup (#666), wikipedia idles at 0.0% but github burns ~166% CPU with a pixel-identical
screen and zero dedup hits. Defect or correct behavior?

## Evidence chain
1. Byte-diff instrumentation on the dedup path (FEATHER_RENDER_DEBUG, [dldiff] logs):
   display lists genuinely differ every frame — float positions in the spatial tree shift
   continuously, item lengths occasionally change. NOT byte-level nondeterminism; the content
   really is different every frame.
2. MutationObserver (attributes+subtree, documentElement): ZERO style/class/other attribute
   mutations in the sampling window — the DOM is not being mutated by JS.
3. `document.getAnimations()`: 13 entries all finished/paused — red herring.
4. **Computed-style sweep: 25 elements with active CSS animations, at least 6+ SVG
   `rect.CornerDot__*` elements with `animation-iteration-count: infinite`,
   `animation-play-state: running` — github's hero/copilot decorative dot-chase.**
5. The keyframes (`corner-dot-chase`): **opacity 1 → 0** — an opacity-only animation.
6. 114 elements carry non-zero transition-duration.

## Verdict
github legitimately runs infinite CSS opacity animations. Continuous invalidation is
spec-correct page behavior — the page IS animating, even where the visual effect is subtle
below pixel-diff visibility. The residual burn is NOT a rendering-loop defect.

The architectural gap it exposes: **servo runs the full pipeline — restyle, layout,
display-list rebuild, retransmit, full raster, present — for every frame of an opacity
animation**. Chrome-class browsers animate opacity/transform on the compositor without
touching layout or raster. Servo has no compositor-animation fast path: all animation is
style-driven on the script thread, and any display-list change re-rasterizes the scene.
On software rasterization (llvmpipe) the per-frame raster cost is enormous; on GPU hardware
it is merely wasteful.

## Implications / fix directions (architectural, not lane-scale)
1. Compositor-driven opacity/transform animations — the big one. Requires sampling
   animations in the compositor (WebRender does not animate; the embedder/compositor must)
   and keeping animated elements in their own stacking-context/layer. Multi-week
   architectural arc, same class as the MSE verdict.
2. Damage-bounded rasterization: even with a new display list every frame, only tiles
   intersecting the animation bounds need re-raster. Whether WebRender's tile-damage
   machinery is wired through servo's GenerateFrame path is unverified — cheapest
   high-value verification next.
3. amazon's 52% residual is presumed same-class (infinite carousel/promo animations) —
   confirm with the same computed-style sweep when convenient.

## Residuals unaffected
- ric-chain hot-drain (spec-allowed busy loop) remains a separate item.
- RAM (github 1.3GB / blank 257MB RSS) remains the worst budget axis — separate dig.

## Addendum — window-size scaling probe (release build)
CPU measured while animating on github at two window sizes: 1280x820 → ~716% (multi-core,
llvmpipe threads), 720x480 → ~450%. Area ratio 3.0x, CPU ratio only 1.6x — a mixed cost
model: a large area-proportional component (full-screen composite+blit through llvmpipe
every frame — environmental, evaporates on GPU hardware) plus a content-cost component
(restyle/layout/display-list/raster of the animated region — hardware-independent).
`renderer.render(size, 0 /* buffer_age */)` in painter.rs:680 always passes buffer_age 0,
so WebRender is told nothing about reusable back-buffer content; tile-level reuse inside
WR is unverified either way.
