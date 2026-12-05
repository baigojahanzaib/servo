# Increment 388: Empty-element caret affinity is architectural

## Question

`inc-384` canonicalizes a caret inside a childless editable element to the
nearest visible text position. Can the reverse accessibility selection action
restore the original empty-element boundary exactly?

Example: in `one<span></span>two`, a DOM caret at `(span, 0)` is visually
adjacent to the start of `two`. If typing there should inherit the span's
formatting, the empty-element affinity matters even though the visible caret
position is unchanged.

## Native-model evidence

Both native browser accessibility models carry more endpoint structure than
AccessKit currently exposes:

- WebKit `TextMarkerData` includes an object ID, offset,
  `Position::AnchorType`, and `Affinity`.
- Chromium `AXPosition` distinguishes tree positions from text positions and
  carries an anchor node, child index or text offset, and upstream/downstream
  affinity.
- AccessKit `TextPosition` carries only `node` plus `character_index`.

The missing distinction is not just upstream/downstream direction. Nested empty
elements can share the same visible position while differing in their exact
container/offset boundary. A single scalar affinity cannot encode that full DOM
boundary.

## Verdict

Exact empty-element affinity cannot round-trip through the current AccessKit
position model. The existing canonicalization is therefore intentional rather
than a small reverse-translation bug: visible caret location is preserved, but
formatting/container affinity can be lost when assistive technology sets the
selection.

Do not repair this with a heuristic that always maps a text-run start to a
neighboring empty element. That would silently change selections that were
legitimately anchored in the text node and would still fail nested or multi-side
cases.

## Architectural options

A faithful mechanism needs one of two larger designs:

1. extend the forked position model with tree-position/boundary metadata
   comparable to Chromium/WebKit, including platform-marker serialization; or
2. expose carefully classified empty editable formatting elements as anchorable
   zero-length text positions without changing their rendered text content.

Either design affects the cross-platform AccessKit data model, reverse editing
actions, text navigation, and platform adapter marker encoding. It should be
designed and validated natively rather than hidden inside the current scalar
reverse offset mapping.
