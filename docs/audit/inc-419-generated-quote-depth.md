# Increment 419: generated quote depth

`open-quote` and `close-quote` do not use fixed first-level quotation marks. CSS defines quote depth
as document-order generated-text state: the number of prior `open-quote` items minus the number of
`close-quote` items before and including the current item. `no-open-quote` and `no-close-quote`
change that depth without generating text. A close operation at depth zero is in error: it is
ignored and inserts no quotation mark.

Servo previously had an explicit `TODO` and always used depth zero. Layout now computes quote depth
with the same architecture as CSS counters: one lazily cached flattened-tree document-order pass per
layout. The pass records ordered open/close resolutions for each generated pseudo element, including
`::before` before descendants and `::after` after descendants. Generated-content construction then
uses the recorded depth for each quote item.

Custom quote lists select the pair at the current depth and repeat the final pair when depth exceeds
the list length. `quotes:auto` continues to use the locale primary pair at depth zero and the locale
alternative pair at nonzero depth. Empty quote lists still suppress visible quote text, but quote
items retain their document-order depth effects.

Chromium CDP accessibility evidence used for validation:

- nested `<q>` produces outer double quotes and inner single quotes
- custom quote depth clamps to the final pair after the list is exhausted
- `no-open-quote` increments depth, so a following `open-quote` uses the inner opening mark
- unmatched `close-quote` at depth zero inserts nothing
- phantom `no-close-quote` paragraphs each reopen at depth zero and only the final close is visible

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_nested_generated_quote_depth`
- `test_accessibility_phantom_and_unmatched_generated_quotes`
- `test_accessibility_display_contents_generated_quote_depth`
- generated-content regression tests

Remaining limitations:

- Dynamic invalidation is incomplete: inserting or removing a quote-depth-changing element does
  not yet regenerate quote text in clean following siblings whose boxes are reused from per-DOM
  slots. A static post-mutation tree produces correct depths; the missing piece is cross-sibling
  box damage, not the quote-depth calculation itself. This needs a separate layout-invalidation
  mechanism because dependencies can cross arbitrary subtree boundaries.
- The simulation does not currently model quote items in `::marker` or nested pseudo-elements;
  unmatched marker items retain their previous depth-zero behavior instead of disappearing.
  matching the existing generated-content architecture.
