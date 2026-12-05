# Increment 412: iroha counter styles

`hiragana-iroha` and `katakana-iroha` are 47-symbol bijective alphabetic counter styles using the
historical iroha ordering, not dictionary ordering. Layout now includes their normative symbol
sequences from CSS Counter Styles, so values wrap into two-letter forms after `す`/`ス` in the same
way as other alphabetic systems.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_predefined_iroha_counter_styles`
- `test_accessibility_predefined_alphabetic_counter_styles`
- `test_accessibility_predefined_numeric_counter_styles`
- `test_accessibility_extends_counter_styles`

Remaining limitations:

- Complex predefined systems such as CJK informal/formal, Hebrew, Armenian, Georgian,
  Japanese/Korean/Chinese formal styles, and Ethiopic numeric still need value-dependent algorithms.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
