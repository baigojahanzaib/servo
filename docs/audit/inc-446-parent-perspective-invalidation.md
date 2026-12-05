# inc-446: dynamic parent-perspective updates and preserve-3d limits

## Dynamic invalidation

Adding or removing a host element's `perspective` property changes the spatial
tree and therefore the affine transform exposed on affected transformed children.
A dynamic accessibility integration test verifies both directions:

- initially flat child `translateZ(1px)` bounds are `0,0,100,50`;
- after `host.style.perspective = '3px'`, bounds become the Chromium-matching
  `-25,-25,125,50`;
- after restoring `perspective: none`, bounds return to `0,0,100,50`.

No additional invalidation code was required. Ordinary style damage rebuilds the
spatial/accessibility representation sufficiently for this mechanism.

## Preserve-3d matrix limitation

The inc-445 ownership rule intentionally folds shared perspective only into the
outermost affected element transform and stops at an enclosing transform. This
prevents double application through AccessKit ancestor composition and is exact
for the validated direct-child and flattening-container cases.

Deep preserve-3d chains are more difficult. In a chain such as

```text
parent perspective P → preserve-3d transform M → child transform C
```

the visual matrix order is `P × M × C`. AccessKit composes independent affine
transforms hierarchically, but extracting affine matrices for `P × M` and `C`
independently can lose z-dependent information even when the final `P × M × C`
projection is affine. A constant child `translateZ()` is the simplest example:
its own x/y matrix is identity, yet it can change scale under the parent
perspective.

Correctly solving that case requires cumulative full-3D composition across the
participating preserve-3d chain while avoiding duplicate transforms already
exposed on intermediate accessibility nodes. That is a separate architectural
increment, not a small adjustment to the inc-445 ownership heuristic. Until then,
deep preserve-3d accessibility geometry remains limited; visual painting and hit
testing are unaffected.
