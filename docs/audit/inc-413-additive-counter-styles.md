# Increment 413: additive predefined counter styles

Armenian, Georgian, and Hebrew predefined counter styles use additive systems: an ordered table of
weighted symbols is consumed greedily from highest weight to lowest. Layout now carries their
normative CSS Counter Styles tables and implements `armenian`/`upper-armenian`,
`lower-armenian`, `georgian`, and `hebrew` through one shared additive formatter.

The Hebrew table includes the special 15/16 substitutions (`טו`/`טז`) required to avoid the
Tetragrammaton-like forms. Armenian covers both uppercase and lowercase alphabets; `armenian` and
`upper-armenian` share the uppercase table. Out-of-range values fall back to ASCII decimal in this
implementation.

Chromium CDP accessibility evidence used for validation:

- Hebrew 16 → `טז`
- Hebrew 1234 → `א׳רלד`
- upper Armenian 1234 → `ՌՄԼԴ`
- lower Armenian 1234 → `ռմլդ`
- Georgian 1234 → `ჩსლდ`
- Georgian 20000 → `20000`

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_predefined_additive_counter_styles`
- `test_accessibility_predefined_iroha_counter_styles`
- `test_accessibility_predefined_alphabetic_counter_styles`
- `test_accessibility_extends_counter_styles`

Remaining limitations:

- Chromium extends Hebrew beyond its specified 1..10999 range and uses the word `אפס` for zero;
  this implementation follows the simpler range/decimal fallback behavior for zero and out-of-range
  values.
- Chromium likewise appears to extend Armenian beyond its specified 1..9999 range.
- Complex CJK informal/formal counter styles and Ethiopic numeric still need value-dependent
  grouping algorithms.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
