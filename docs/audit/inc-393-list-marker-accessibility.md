# Inc 393: List marker accessibility

## Finding

Servo already stores `::marker` boxes in the originating list item's pseudo-element
layout data, including both inside and outside marker placements. The generated-text
mechanism from inc-392 can therefore use the same fragment-backed extraction rather
than recomputing list-style counter strings itself.

## Mechanism

List items materialize a virtual `ListMarker` child before any `::before`, normal,
and `::after` accessibility children. Its value and bounds are read from the rendered
`::marker` fragments. This preserves the rendered marker suffix and any custom
`content`/text-transform behavior produced by layout. Dynamic restyles use the same
virtual-node reconciliation as other generated content.

The marker is exposed as a semantic child of the list item even when
`list-style-position: outside` places its visual box outside the principal box.
This matches the accessibility abstraction: placement is geometry, while the marker's
semantic ownership remains the list item.

## Validation

Linux validation on the implementation branch: compile check passes; outside and inside marker tests expose `ListMarker` with the rendered `"• "` value and correct placement-dependent bounds; a dynamic list-style mutation test verifies updates to decimal and removal for `none`.

## Remaining limitations

- Servo's list counter model currently uses the engine's existing counter
  representation behavior; accessibility intentionally mirrors rendering rather
  than correcting list-counter semantics.
- Image markers remain replaced content and are not yet exposed as embedded objects.
- Per-character marker geometry is not exposed.
