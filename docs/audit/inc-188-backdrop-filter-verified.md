# Increment 188 — backdrop-filter verified at visual parity with Chrome

## Method

Side-by-side real-display (:0) probe: identical page in feather (release,
post-SW-fix) and Chrome, same viewport content — gradient background, two
solid circles, five panels: blur(20px), blur(20px)+saturate(180%),
brightness(0.6), invert(70%), and a no-filter translucent control.

## Result: PARITY on all probed functions

- blur(20px): correct frosted-glass translucency over bright content — the
  panel over the yellow circle shows the same blurred yellow diffusion as
  Chrome. This is the glassmorphism path (apple/linear-style nav bars and
  cards) — the highest-value case
- blur+saturate(180%): matching vivid translucent rendering
- brightness(0.6): matching dimming of backdrop content
- invert(70%): matching inversion tint
- no-filter control: flat translucency in both — confirms the control path

## Invalidation under motion: VERIFIED (same-day follow-up)

Animated probe: CSS-animated circle sliding beneath a fixed blur(25px) panel,
two frames ~2s apart. The blurred backdrop content tracks the moving circle —
and the panel-edge compositing is exact (circle crisp outside the panel,
blurred inside). The invalidation pipeline re-renders the filtered backdrop
as underlying content changes. The stale-backdrop defect class is refuted.

## Caveats (honest scope)

- Not probed: contrast/hue-rotate/grayscale/opacity/sepia filter functions,
  nested/stacked backdrop-filters, SVG filter references.
- Visual comparison was by-eye on scaled screenshots; no pixel-diff harness.

## Table update

backdrop-filter: PARTIAL → IMPLEMENTED-verified. Master table row 288
should read: visual parity for blur/saturate/brightness/invert, static and
under-motion both verified.
