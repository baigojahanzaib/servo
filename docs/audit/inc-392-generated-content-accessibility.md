# Inc 392: CSS generated content accessibility

## Finding

`::before` and `::after` generated text participated in layout but was absent
from the accessibility tree. A regression page with `content: 'before '`,
normal text, and `content: ' after'` exposed only the normal text.

## Mechanism

Generated pseudo-element content does not correspond to a DOM text node, so it
cannot use the normal opaque-node accessibility identity. Elements now materialize
at most two virtual child nodes, one for rendered `::before` text and one for
rendered `::after` text. The virtual nodes are ordered around the element's real
flat-tree children, matching generated-content painting order.

The extraction reads the pseudo-element fragments stored in layout data rather
than reparsing the CSS `content` property. Text is recovered through the text
run's transformed-text mapping, so white-space collapsing and text transforms
match rendering. Pseudo-element box fragments provide the virtual node bounds.
This covers strings, quotes, counters, and mixed generated text because all of
those paths already become text fragments during box construction.

The normal prefix-preserving child reconciliation is retained for elements
without generated content. The generalized child sequence path is used only
while generated virtual nodes participate, and dynamic restyles add, update, or
remove those nodes with the pseudo-element fragments.

## Validation

Linux debug validation on this lane:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_generated_content` passes. The exposed order is
  `before `, `real`, ` after`, with distinct bounds for each node.
- `test_accessibility_generated_content_dynamic` passes for dynamically adding
  and removing generated content through a class mutation.
- Focused structural regression tests pass: basic mutation, partial subtree
  move/delete, mutation move nodes, dynamic input text updates, and empty
  contenteditable text-run lifecycle.

## Remaining limitations

- `::marker` and other pseudo elements are not exposed by this mechanism; only
  `::before` and `::after` are currently materialized.
- Replaced generated content such as `content: url(...)` has no embedded-object
  accessibility representation here.
- Generated text nodes currently expose value and bounds but not per-character
  positions and widths. Multi-item generated content can concatenate text from
  independent text runs, so correct character geometry requires an explicit
  cross-run coordinate model rather than reusing single-DOM-node geometry.
- Generated content inside editing hosts is exposed as static text. It is not
  part of the editable selection position model.
