# Increment 426: marker quote depth

## Finding

Marker boxes are the first child of a list item, before `::before`. Generated quote operations in
`::marker` therefore participate in document-order quote depth before any generated content on the
originating list item. Servo's quote simulation covered only `::before` and `::after`, so a marker
`open-quote` did not increase depth for following generated content: `li::before` incorrectly used
the outer quote pair again instead of the nested pair.

The quote simulation now includes list-item marker boxes in flattened-tree order before `::before`.
Marker quote snapshots therefore resolve their own occurrences and affect subsequent generated quote
depth. Counter manipulation properties remain inapplicable to markers as documented in increment 425;
quote operations are part of the allowed marker `content` property and do participate.

## Validation

Linux validation with the HarfRust-only Servo test configuration:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_marker_generated_quote_depth` passes.
- `test_accessibility_nested_generated_quote_depth` passes.
- `test_accessibility_display_contents_generated_quote_depth` passes.
- `test_accessibility_unclosed_generated_quote_depth_across_siblings` passes.
- `test_accessibility_dynamic_generated_quote_depth_invalidation` passes.
- `test_accessibility_list_marker_text` passes.

## Remaining limitations

- Nested pseudo-elements such as `::before::marker` remain outside counter and quote simulation.
- Quote/counter invalidation is still conservative when any restyle occurs in a document using
  generated document-order state.
