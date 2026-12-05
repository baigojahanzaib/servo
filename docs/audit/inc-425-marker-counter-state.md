# Increment 425: marker counter state

## Finding

Marker boxes are generated before `::before` in a list item and their `content` property is resolved
exactly like other generated content. Servo's document-order counter simulation covered elements,
`::before`, and `::after`, but not `::marker`. As a result, custom marker content such as
`content: "[" counter(list-item) "]"` resolved against no marker snapshot and exposed `[0]` for every
item instead of `[1]`, `[2]`, and so on.

The counter simulation now includes list-item marker boxes in flattened-tree order before `::before`
and snapshots their inherited counter state. Counter uses in marker content can instantiate missing
counters like uses in other generated content.

CSS Lists allows the `content` property on `::marker`, but does not allow counter-reset,
counter-increment, or counter-set to apply to marker boxes. The implementation therefore does not
apply those manipulation properties while processing markers; it only instantiates counter uses and
records the snapshot needed to resolve marker content. A regression test covers that boundary.

Chromium headless CDP evidence on this VM exposes an empty marker for counter-only marker content,
even though string marker content is exposed and CSS Lists defines marker content exactly as for
`::before`. Servo follows the specification mechanism here; this is another narrow counter/marker
interop divergence rather than evidence that marker counters should always be zero.

## Validation

Linux validation with the HarfRust-only Servo test configuration:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_marker_content_counter_values` passes.
- `test_accessibility_marker_counter_properties_do_not_apply` passes.
- `test_accessibility_ordered_list_counter_values` passes.
- `test_accessibility_list_marker_text` passes.
- `test_accessibility_custom_counter_style_list_markers` passes.
- `test_accessibility_generated_content_missing_counters_instantiate_zero` passes.
- `test_accessibility_dynamic_counter_increment_invalidation` passes.

## Remaining limitations

- Generated quote operations in `::marker` still use the depth-zero fallback; quote simulation does
  not yet include marker boxes.
- Nested pseudo-elements such as `::before::marker` are outside the flattened-tree counter and quote
  simulations.
