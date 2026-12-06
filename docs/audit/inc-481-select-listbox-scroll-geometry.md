# inc-481: select listbox scroll geometry

Date: 2026-12-06

## Concrete defect

Persistent listbox option rows retained their unscrolled accessibility bounds
after keyboard selection scrolled the listbox. The visual rows moved correctly,
but the retained accessibility tree had no node for the private UA-shadow
scroll container: accessibility flattening intentionally bypasses anonymous
widget containers and exposes their semantic rows directly under the select.
Scroll-only updates resolve transforms through the scroll container's opaque
layout node, so there was no retained node to receive the scroll offset and no
transform reached the exposed rows.

## Mechanism

The persistent listbox scroll container now carries `role="presentation"`.
Presentation maps to a transparent AccessKit `GenericContainer`, so platform
consumers still do not see an extra widget node. The explicit role is enough
for accessibility flattening to retain the container internally, however,
which lets the existing scroll-only update path find it and apply the scroll
transform to its row children. Nested optgroup groups inherit that transform
through normal transform composition.

## Coverage

`test_accessibility_select_listbox_scroll_bounds` verifies that the final
option starts outside the visible three-row listbox, moves inside it after
End-key scrolling, and that the first option moves above the visible area. The
scrolled target option is inside an optgroup, covering transform propagation
through the nested group hierarchy.

## Deferred

The transparent container owns the serialized scroll offsets. Native listbox
hosts may additionally need to mirror scroll position/range metadata for
platform accessibility clients; that ownership decision is separate from the
row-geometry fix.
