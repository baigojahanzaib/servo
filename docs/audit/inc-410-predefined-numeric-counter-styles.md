# Increment 410: predefined numeric counter styles

Several predefined counter styles are positional decimal digit systems rather than zero-only marker
glyphs. Servo already represented `decimal`, `decimal-leading-zero`, alphabetic, and Roman values
numerically, but these script-specific decimal systems still used their historical zero-value
representation for every integer.

Layout now maps each decimal digit into the corresponding script digit for `arabic-indic`,
`bengali`, `cambodian`/`khmer`, `cjk-decimal`, `devanagari`, `gujarati`, `gurmukhi`, `kannada`,
`lao`, `malayalam`, `mongolian`, `myanmar`, `oriya`, `persian`, `tamil`, `telugu`, `thai`, and
`tibetan`. Negative values retain the default ASCII hyphen before the localized magnitude.

Chromium CDP evidence used for the mechanism: 102 formats as `١٠٢` in `arabic-indic` and `一〇二` in
`cjk-decimal`; -12 formats as `-۱۲` in `persian`.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_predefined_numeric_counter_styles`
- `test_accessibility_generated_content_custom_counter_styles`
- `test_accessibility_extends_counter_styles`
- `test_accessibility_extends_predefined_decimal_descriptors`
- `test_accessibility_custom_counter_style_marker_descriptors`

Remaining limitations:

- Non-positional predefined systems such as CJK informal/formal, Hebrew, Armenian, Georgian,
  Japanese/Korean/Chinese formal styles, and Ethiopic numeric still need value-dependent algorithms.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
