# Generated content with `display: contents`

## Verdict

`display: contents` pseudo-elements require two mechanism changes beyond ordinary generated-content alternative text:

1. The pseudo-element has no `LayoutBoxBase`, so the resolved alternative-text payload cannot use the storage added for boxed pseudo-elements.
2. Its generated fragments are spliced into the surrounding formatting context, so they are not present in the pseudo-element layout box's fragment list.

A persistent raw `OpaqueNode` side table remains the wrong architecture: it would need independent lifetime invalidation while DOM nodes and accessibility generations change. The implemented mechanism instead makes the layout-owned `LayoutBox::DisplayContents` variant a small `DisplayContentsLayoutBox` containing the existing shared inline styles plus a layout-generation-scoped alternative-text cell. Accessibility reads that cell through the same pseudo-element layout-data chain used for ordinary layout boxes.

Because the display-contents pseudo-element has no principal fragment of its own, accessibility falls back to collecting leaf text/image fragments with the exact pseudo-element `Tag` from the fragment tree. The scan is gated on an actual display-contents pseudo layout box. That gate is required correctness, not just optimization: constructing an eager pseudo node merely to test whether it exists can panic for an element without style data.

Counter resolution also treats non-`display: none` generated pseudo-elements as document-order participants, including `display: contents`. Otherwise a use such as `content: counter(n) / 'Chapter ' counter(n)` has no counter-state snapshot and incorrectly resolves the alternative text as `Chapter 0`.

## Validation

Linux compile validation passed with `cargo check -p servo --no-default-features --features harfrust`. Focused runtime validation passed for:

- `test_accessibility_generated_content_display_contents_alt_counter`: `counter-reset: n 4` plus `display: contents` exposes `Chapter 4`, matching Chromium CDP evidence.
- `test_accessibility_generated_content_alt_counters`
- `test_accessibility_generated_content_dynamic_alt_counter`
- `test_accessibility_generated_content_alt_attr`

Running multiple accessibility tests in one process can still hit the known global `Opts` test-harness conflict; focused tests were run individually.

## Remaining limitations

- The fragment-tree scan returns leaf text/image fragments in fragment traversal order. Complex nested ordering, fragmented lines, and bidi reordering need broader coverage before being treated as exact document order.
- Alternative text intentionally has no character geometry because it need not correspond one-to-one with rendered visual text.
- This does not implement full serialized tree-scoped-reference capture for counter styles; the existing element-tree lookup approximation still applies.
