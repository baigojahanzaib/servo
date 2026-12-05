# inc-448: display-contents unions rendered descendant geometry

## Problem

The display-`contents` generated-content fix in inc-447 exposed two deeper union
gaps:

1. generated pseudo-elements belonging to descendants were omitted; and
2. ordinary out-of-flow descendants were omitted when an intermediate element's
   principal border box did not contain them.

The shared box-area query recursively visits direct DOM children of a display-
`contents` node, but for each normal child it returns only that child's own box.
That is correct for ordinary element geometry, yet insufficient for the special
display-`contents` accessibility rule: the host's bounds are the union of its
rendered descendants.

A Chromium-style regression shape was reproduced in Servo before the fix: an
outer display-`contents` host containing a 10×10 positioned child, with either
a positioned generated pseudo-element or an ordinary positioned grandchild at
(100,100), still exposed only the 10×10 child rect.

## Implementation

Accessibility now walks the flattened descendant subtree of a display-
`contents` host once and unions:

- each rendered descendant's ordinary border geometry;
- generated marker/before/after fragment geometry for the host and every
  descendant element.

For these hosts this walk replaces the shared query's shallower recursive union,
rather than adding a duplicate pass on top of it. Nested display-`contents`
elements are not queried as boxes because they delegate rendering to children
that the same iterative walk already visits. This avoids repeatedly unioning the
same nested subtree. Geometry remains untransformed document CSS-pixel geometry;
transforms and sticky offsets stay in AccessKit affine transforms.

Dynamic geometry initially remained stale because layout damage was applied only
to the damaged descendant or layout root. Accessibility damage ingestion now
adds `AccessibilityDamage::Layout` to every flattened-tree display-`contents`
ancestor of a layout-damaged node, causing those hosts to recompute their union
when deep descendant geometry changes.

## Validation

Focused Linux accessibility tests pass for:

- the pre-existing display-`contents` DOM-child union;
- direct generated content extending the union;
- generated-only display-`contents` host exposure;
- generated pseudo-element geometry on a nested descendant;
- ordinary nested out-of-flow descendant geometry;
- dynamic ordinary descendant geometry invalidation;
- dynamic generated pseudo-element geometry invalidation;
- generated alt-counter and quote-depth regressions.

## Limitations

- This union is accessibility-specific and intentionally does not change DOM
  geometry APIs such as `getBoundingClientRect`.
- Fragment-level overflow not represented by a DOM node, generated fragment, or
  principal box may still need fragment-tree-native bounds if a real case is
  found.
