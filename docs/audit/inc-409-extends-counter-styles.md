# Increment 409: extends counter styles

`system: extends <name>` does not generate text by itself. It flattens the extended counter style's
algorithm and then applies descriptor inheritance: descriptors explicitly set on the extending rule
replace the corresponding extended descriptors, while unset descriptors are inherited. The flattened
algorithm can itself come from another custom `extends` rule or from a predefined counter style.

Layout now resolves custom counter styles into an effective descriptor set before generating text.
This preserves the existing cyclic, numeric, alphabetic, symbolic, fixed, and additive algorithms,
while allowing `extends` chains to inherit or override `negative`, `prefix`, `suffix`, `range`,
`pad`, and `fallback`. Recursion depth is bounded so cyclic references fall back to decimal rather
than recursing indefinitely.

`decimal` and `decimal-leading-zero` are represented as real predefined numeric algorithms when used
as `extends` targets. In particular, negative descriptors can be overridden and an explicit `pad`
descriptor replaces the intrinsic two-digit padding of `decimal-leading-zero`. Chromium CDP evidence:
`extends decimal-leading-zero` produces `03` for 3, while adding `pad: 4 'x'` produces `xxx3`;
`extends decimal` with `negative: '(' ')'` produces `(3)` for -3.

The same investigation showed that custom `pad` metadata applies to `counter()` as well as list
markers: Chromium exposes `xxx1` for a numeric counter with `pad: 4 'x'`. Counter text therefore
uses the same padded magnitude as marker text, while continuing to omit prefix and suffix.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_extends_counter_styles`
- `test_accessibility_extends_counter_style_descriptor_inheritance`
- `test_accessibility_extends_predefined_decimal_descriptors`
- `test_accessibility_generated_content_custom_counter_styles`
- `test_accessibility_custom_counter_style_dynamic_update`
- `test_accessibility_custom_counter_style_list_markers`
- `test_accessibility_custom_counter_style_marker_descriptors`
- `test_accessibility_generated_content_inline_symbols_counter_styles`

Remaining limitations:

- Most non-decimal predefined counter styles are still opaque predefined algorithms, so descriptor
  overrides cannot yet decompose their internal symbols, padding, or negative representation.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
- `speak-as` metadata is still not consumed by accessibility exposure.
