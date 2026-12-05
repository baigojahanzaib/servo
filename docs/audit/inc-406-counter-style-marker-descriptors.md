# Increment 406: counter-style marker descriptors

Custom `@counter-style` list markers now apply `prefix`, `suffix`, and `pad` descriptors. Counter
functions intentionally keep their existing behavior: Chromium exposes the counter representation
without those outer marker descriptors, while list markers include them. Padding is inserted after
any negative prefix and before the magnitude, and its minimum length includes the negative prefix
and suffix. Chromium evidence for binary negative markers with `pad: 5 '0'` produced `<(001)>` and
`<(010)>`; the Servo regression test asserts the same.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_custom_counter_style_marker_descriptors`

Remaining limitations:

- `extends` systems are not yet resolved and fall back to decimal.
- Counter-style lookup is document-global and does not yet implement shadow-tree scoping.
- Speak-as metadata is not consumed by accessibility exposure.
