# inc-443: affine-projected 3D transforms in accessibility

## Problem

Accessibility previously exposed a CSS transform only when WebRender classified the
whole matrix as two-dimensional. This omitted `rotateX()`, `rotateY()`,
`translateZ()` combinations, and perspective-function transforms even when their
projection of the element's own plane is exactly affine. Assistive technology
therefore received untransformed bounds for content whose visible geometry was
scaled or rotated in depth.

## Matrix analysis

WebRender stores a column-vector `Transform3D`. For a point in the element-local
`z = 0` plane, the projected homogeneous coordinates are:

```text
x' = x·m11 + y·m21 + m41
y' = x·m12 + y·m22 + m42
w' = x·m14 + y·m24 + m44
```

The x/y projection is affine exactly when `m14` and `m24` are zero. In that case
`w'` is the constant `m44`; dividing all six affine coefficients by `m44` gives
the exact projected affine transform. This handles ordinary 3D rotations and
constant-denominator perspective functions. If `m14` or `m24` is nonzero, x/y
undergo a true projective warp and cannot be represented by AccessKit's affine
transform. If `m44` is not positive, conservatively omit the transform rather
than expose a misleading approximation.

## Implementation

`affine_for_fast_layout_transform` no longer requires WebRender's `is_2d`
classification. It extracts affine coefficients for any transform whose input
element plane has a constant positive homogeneous denominator and normalizes by
that denominator. Truly projective transforms remain omitted.

## Validation

Linux compile/runtime validation passed for:

- `rotateX(60deg)` exposed as affine bounds with the height projected by cos(60°);
- `rotateY(60deg)` exposed as affine bounds with the width projected by cos(60°);
- `perspective(3px) translateZ(1px)` scaling bounds by 1.5, matching
  `getBoundingClientRect().width == 150`;
- an x-dependent `matrix3d()` projective warp remaining omitted;
- existing transform-origin, nested rotation/translation, dynamic mutation,
  scroll composition, and sticky×CSS-transform regression tests.

## Limitations

- Shared parent `perspective` reference frames are still not represented in
  accessibility. This increment concerns the element's own transform matrix.
- A child transformed out of its parent's plane, such as `translateZ()` below a
  rotated 3D parent, can require cross-element 3D composition that local affine
  node transforms cannot represent independently.
- Preserve-3d rendering contexts and deeply nested 3D intersections remain a
  separate visual/accessibility architecture problem.
