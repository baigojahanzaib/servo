# inc-237 — transform animation layout-query correctness fallback

Status: implementation in progress. This documents a verified inc-235 semantic defect and the conservative fix.

## Measured defect

Fixture: `/home/ubuntu/wltest/transformanim-computed.html`, sampling both `getComputedStyle(box).transform` and `box.getBoundingClientRect().left` every 500ms while the inc-235 `translateX` animation runs.

With the preference off, style and geometry advanced together, for example:

```text
t=1101 transform=matrix(1, 0, 0, 1, 79.5895, 0) left=79.58
t=3102 transform=matrix(1, 0, 0, 1, 239.644, 0) left=239.65
```

With `FEATHER_COMPOSITOR_TRANSFORM_ANIMATIONS=1`, every probe remained exactly zero even though the box visibly moved:

```text
t=1077 transform=matrix(1, 0, 0, 1, 0, 0) left=0.00
t=5080 transform=matrix(1, 0, 0, 1, 0, 0) left=0.00
```

This is the expected consequence of suppressing animation dirtying without adding a query-time compensation path: script-visible computed style and layout geometry remain at the initial display-list/sampled style state while only WebRender's dynamic scene binding advances.

## Intended fix

Conservative fallback: before any `LayoutQuery` reflow, dirty nodes that currently have transform-animation bindings. The query then forces normal style/layout sampling at the query timestamp, restoring synchronous `getComputedStyle` and geometry-query correctness. `resolved_style_query` needs an additional explicit dirty call before its clean-state flush skip and cache check; otherwise a dynamically animated document looks clean, skips the very reflow that would perform the fallback, and returns the stale cached/layout style. Pages that query animated geometry or computed style every frame will therefore lose the optimization while querying; that is the correct semantic tradeoff. Normal playback without queries keeps the dynamic path.

Validation must show both probe series advancing and continuous playback still avoiding per-tick layout when no query is running.

## Implementation

The fallback is intentionally conservative:

1. `AnimationManager` exposes `dirty_transform_animation_nodes_for_query`, which looks up every node currently carrying a transform binding in `rooted_animation_nodes` and applies `NodeDamage::Style`.
2. `Window::reflow` invokes that hook before calculating the restyle reason for every `ReflowGoal::LayoutQuery`.
3. `Window::resolved_style_query` invokes the same hook before consulting its clean-state cache/skip path. This is required because a dynamically animated document otherwise has no pending invalidation, so the query never enters the reflow where step 2 runs.

This is deliberately not targeted to the queried element: trusted layout addresses cannot be compared directly with script `OpaqueNode` values, and transform animations are rare enough in the experimental path that conservative invalidation is acceptable.

## Exact-commit validation

Release build: exit 0.

Synchronous computed-style and geometry probe (`transformanim-computed.html`, 12 probes in each mode):

```text
off alive True probes 12
[console.Log] TRANSFORM_PROBE t=207 transform=matrix(1, 0, 0, 1, 7.0671, 0) left=7.07
[console.Log] TRANSFORM_PROBE t=607 transform=matrix(1, 0, 0, 1, 39.95, 0) left=39.95
[console.Log] TRANSFORM_PROBE t=1107 transform=matrix(1, 0, 0, 1, 79.1215, 0) left=79.12
[console.Log] TRANSFORM_PROBE t=1607 transform=matrix(1, 0, 0, 1, 119.729, 0) left=119.73
[console.Log] TRANSFORM_PROBE t=2107 transform=matrix(1, 0, 0, 1, 158.354, 0) left=158.35
[console.Log] TRANSFORM_PROBE t=2608 transform=matrix(1, 0, 0, 1, 199.03, 0) left=199.03
[console.Log] TRANSFORM_PROBE t=3108 transform=matrix(1, 0, 0, 1, 239.735, 0) left=239.73
[console.Log] TRANSFORM_PROBE t=3608 transform=matrix(1, 0, 0, 1, 277.847, 0) left=277.85
[console.Log] TRANSFORM_PROBE t=4108 transform=matrix(1, 0, 0, 1, 318.599, 0) left=318.60
[console.Log] TRANSFORM_PROBE t=4608 transform=matrix(1, 0, 0, 1, 358.822, 0) left=358.82
[console.Log] TRANSFORM_PROBE t=5109 transform=matrix(1, 0, 0, 1, 399.559, 0) left=399.57
[console.Log] TRANSFORM_PROBE t=5609 transform=matrix(1, 0, 0, 1, 38.5446, 0) left=38.55

on alive True probes 12
[console.Log] TRANSFORM_PROBE t=170 transform=matrix(1, 0, 0, 1, 7.35402, 0) left=7.35
[console.Log] TRANSFORM_PROBE t=570 transform=matrix(1, 0, 0, 1, 38.4057, 0) left=38.40
[console.Log] TRANSFORM_PROBE t=1070 transform=matrix(1, 0, 0, 1, 79.0141, 0) left=79.02
[console.Log] TRANSFORM_PROBE t=1571 transform=matrix(1, 0, 0, 1, 119.756, 0) left=119.75
[console.Log] TRANSFORM_PROBE t=2072 transform=matrix(1, 0, 0, 1, 158.627, 0) left=158.63
[console.Log] TRANSFORM_PROBE t=2572 transform=matrix(1, 0, 0, 1, 199.105, 0) left=199.10
[console.Log] TRANSFORM_PROBE t=3072 transform=matrix(1, 0, 0, 1, 239.751, 0) left=239.75
[console.Log] TRANSFORM_PROBE t=3573 transform=matrix(1, 0, 0, 1, 279, 0) left=279.00
[console.Log] TRANSFORM_PROBE t=4073 transform=matrix(1, 0, 0, 1, 320.201, 0) left=320.20
[console.Log] TRANSFORM_PROBE t=4574 transform=matrix(1, 0, 0, 1, 359.703, 0) left=359.70
[console.Log] TRANSFORM_PROBE t=5075 transform=matrix(1, 0, 0, 1, 0.553113, 0) left=0.55
[console.Log] TRANSFORM_PROBE t=5575 transform=matrix(1, 0, 0, 1, 39.2893, 0) left=39.28
```

The feature-on series now advances through the same range as the control, including the wrap at the end of the 5s animation. Computed `transform` and `getBoundingClientRect().left` agree to the probe's two-decimal formatting.

No-query visual/control validation on the simple infinite fixture:

```text
inc237-on enabled True alive True positions [(3, (273.0, 279.0, 2500)), (5, (431.0, 279.0, 2500)), (7, (193.0, 279.0, 2500)), (9, (351.0, 279.0, 2500))]
inc237-on rebuild_lines []
inc237-on phase_lines []
inc237-on panic False
```

Thus normal playback still moves visually with no measured continuous stacking-context or layoutphase work, while synchronous queries recover correct values by paying for restyle/layout only around the query.

## Remaining limitations

- Querying every frame intentionally collapses the optimization back to normal layout-driven animation. That is semantically required unless layout gains a way to answer queries directly from the same sampled animation state used for WebRender dynamic properties.
- The invalidation is broad across all nodes with bindings, not just the queried node. This is conservative and simple; a future address-safe targeting scheme could reduce unnecessary work.
- This does not resolve fragmented-element binding duplication or full compositor-owned animation sampling.
