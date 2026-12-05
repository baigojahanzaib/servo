# inc-447: display-contents bounds include generated geometry

## Problem

`display: contents` elements generate no principal box. Servo's shared box-area
query already computes their geometry as the recursive union of rendered DOM
children, but pseudo-element generated content is not part of the DOM child list.
A display-`contents` element whose visual output came from `::before` or
`::after` therefore exposed no generated geometry in its accessibility bounds,
and mixed content omitted the generated part of the union.

## Implementation

When accessibility computes bounds for a node whose rendering type delegates to
its children, it now explicitly unions the rendered border geometry of that
element's marker/before/after generated fragments. This uses the same cumulative
fragment geometry as generated-content accessibility exposure and remains in the
untransformed document coordinate space expected by AccessKit; CSS transforms
continue to be represented separately as affine node transforms.

The stale TODO claiming that display-`contents` descendant union bounds were
unimplemented was removed. Ordinary DOM descendant unioning was already present
in the shared query; this increment closes the generated-content hole.

## Validation

Linux compile/runtime validation passed for:

- multiple absolutely positioned DOM children unioning into one display-
  `contents` host rect;
- generated geometry extending that union beyond a small DOM child;
- a host with only generated content remaining exposed and receiving the
  generated rect;
- the pre-existing display-`contents` bounds regression;
- generated alt-counter and generated quote-depth regressions.

## Limitations

- The recursive DOM-child query still relies primarily on descendant principal
  boxes. Deeply nested generated content or out-of-flow descendants can require
  a more complete rendered-descendant union and remain follow-up work.
- Bounds are raw document geometry by design. Transforms and sticky offsets are
  communicated through AccessKit affine transforms rather than baked into these
  rectangles.
