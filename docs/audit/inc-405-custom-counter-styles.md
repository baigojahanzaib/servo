# Increment 405: custom `@counter-style` rules

Servo's stylo parser previously recognized `@counter-style` only in Gecko builds, so Servo discarded
the rules before the stylist could collect them. The fork now parses them in Servo as well and
resolves document-level rules when layout formats `counter()`, `counters()`, and list markers.

The initial resolver implements cyclic, numeric, alphabetic, symbolic, fixed, and additive systems;
custom numeric negative signs; explicit ranges; named fallbacks; and recursion protection. Chromium
accessibility-tree evidence for the covered custom styles produced `101`, `(11)`, `xy`, `101`, and
`VIII` in order, plus binary list markers `1. ` and `10. `; Servo regression tests assert the same
representations.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_generated_content_custom_counter_styles`
- `test_accessibility_custom_counter_style_list_markers`

Remaining limitations:

- `extends` systems are not yet resolved and fall back to decimal.
- `prefix`, `suffix`, and `pad` descriptors are not yet applied to list markers.
- Counter-style lookup is document-global and does not yet implement shadow-tree scoping.
- Speak-as metadata is not consumed by accessibility exposure.
