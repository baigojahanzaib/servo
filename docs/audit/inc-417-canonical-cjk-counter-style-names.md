# Increment 417: canonical CJK counter-style names

CSS Counter Styles now defines canonical names for the longhand CJK styles, with the older
`*-informal` / `*-formal` spellings retained as aliases in the informal cases. Stylo's predefined
counter-style tables predated those canonical names, so `counter(n, japanese)`, `korean-hangul`,
`korean-hanja`, `simp-chinese`, and `trad-chinese` were parsed as unknown custom names and produced
no useful predefined representation.

The vendored stylo predefined tables now include the canonical names. Layout maps them to the same
implementations as their legacy aliases:

- `japanese` → Japanese informal
- `korean-hangul` → Korean Hangul
- `korean-hanja` → Korean Hanja informal
- `simp-chinese` → simplified Chinese informal
- `trad-chinese` → traditional Chinese informal

Marker suffix selection now recognizes the canonical names as well.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_canonical_cjk_counter_style_names`
- `test_accessibility_chinese_counter_styles`
- `test_accessibility_cjk_limited_counter_styles`

Remaining limitations:

- Counter-style lookup remains document-global rather than shadow-tree scoped.
