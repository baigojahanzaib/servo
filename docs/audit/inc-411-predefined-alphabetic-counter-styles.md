# Increment 411: predefined alphabetic and fixed counter styles

Several additional predefined counter styles are simple value-dependent algorithms rather than
zero-only marker glyphs. Layout now implements:

- `lower-greek` as a 24-letter bijective alphabetic system.
- `hiragana` and `katakana` as 48-letter bijective alphabetic systems, including the archaic
  `ゐ`/`ゑ` and `ヰ`/`ヱ` positions required by Chromium numbering.
- `cjk-earthly-branch` as fixed symbols `子` through `亥` for values 1 through 12.
- `cjk-heavenly-stem` as fixed symbols `甲` through `癸` for values 1 through 10.

Values outside the fixed ranges fall back to `cjk-decimal` for nonnegative values. Chromium evidence
also showed that negative `cjk-decimal` itself falls back to ASCII decimal (`-12`, not `-一二`), so
this change corrects the negative behavior introduced with the positional digit systems. Negative
alphabetic values likewise use ASCII decimal fallback.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_predefined_alphabetic_counter_styles`
- `test_accessibility_predefined_numeric_counter_styles`
- `test_accessibility_generated_content_custom_counter_styles`
- `test_accessibility_extends_counter_styles`

Remaining limitations:

- `hiragana-iroha` and `katakana-iroha` use historical poem ordering and are not yet implemented.
- Non-positional predefined systems such as CJK informal/formal, Hebrew, Armenian, Georgian,
  Japanese/Korean/Chinese formal styles, and Ethiopic numeric still need value-dependent algorithms.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
