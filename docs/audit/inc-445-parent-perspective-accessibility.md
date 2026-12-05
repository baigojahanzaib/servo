# inc-445: parent perspective in accessibility transforms

## Problem

The CSS `perspective` property creates a shared perspective reference frame for
transformed children. It is not an element-owned transform on the perspective
host, so the element-owned transform extraction from inc-443 could not represent
it. Accessibility therefore exposed a child `translateZ()` as flat even when the
shared parent perspective visibly scaled it.

## Correct ownership model

The perspective frame must not be exposed as a direct transform on the host.
Untransformed children in the z=0 plane remain visually flat, so applying the
perspective matrix to the whole host subtree would over-transform ordinary
content. Instead, spatially enclosing perspective frames are folded into the
outermost element-owned transform they affect.

The upward spatial-tree walk stops at an enclosing element transform. That outer
transform already receives the perspective fold; folding it again into nested
transforms would double-apply it through AccessKit's ancestor transform
composition. This also matches the flattening behavior of ordinary transformed
intermediate containers.

Composition uses the full 3D matrices in spatial order: the element transform
applies first, then the shared parent perspective. Only after that composition
is the inc-443 affine projection test applied. If the composed homogeneous
denominator depends on x or y, the result is a true projective warp and remains
omitted rather than approximated.

## Validation

Linux compile/runtime validation passed for:

- parent `perspective: 3px` with child `translateZ(1px)`, producing Chromium-
  matching bounds x=-25, y=-25, width=150, height=75;
- untransformed children below the same perspective host remaining flat;
- parent perspective plus child `rotateX(60deg)` becoming projective and being
  conservatively omitted;
- an intermediate flattening transform preventing the grandparent perspective
  from being applied twice to a nested `translateZ()` child;
- existing rotateX/constant-perspective affine projection regressions.

## Limitations

- Parent-perspective rotation generally remains omitted because its true result
  is projective, not affine. This is preferable to exposing the incomplete flat
  projection that inc-443 produced when the parent perspective was ignored.
- Preserve-3d scenes with nested participating transforms require further
  validation; the spatial-tree ownership rule is designed to avoid double
  application, but deeply nested 3D intersection geometry is outside AccessKit's
  affine transform model.
- Hit testing and painting were already correct; this increment concerns the
  geometry exposed to assistive technology.
