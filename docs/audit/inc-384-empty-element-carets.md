# Increment 384: Empty-element contenteditable carets

## Defect

A caret boundary inside a childless editable element, such as
`collapse(emptySpan, 0)` in `one<span></span>two`, could not be resolved. The
endpoint resolver looked for a child text position inside the empty element,
found neither a following nor preceding child, and returned no endpoint because
the container was not the editing host.

## Mechanism

After atomic text-position leaves (`<br>` and embedded objects) have been
resolved, a boundary in any remaining childless element is reinterpreted as the
parent child-index boundary occupied by that element. Nested empty elements
collapse outward through the same rule. The normal nearest-text/object boundary
resolution then represents the visible insertion position without inventing a
text node inside the empty element.

Atomic leaves are deliberately resolved before this rewrite so an endpoint on an
editable line break or embedded object remains anchored to that object's own
U+FFFC/newline position rather than escaping to its parent.

## Validation

Linux runtime tests pass for:

- caret serialization at `collapse(emptySpan, 0)`, exposed at the adjacent text
  position between `one` and `two` (character index 3);
- the existing embedded-object endpoint regression test.

This is Linux engine validation only, not native macOS VoiceOver validation.
