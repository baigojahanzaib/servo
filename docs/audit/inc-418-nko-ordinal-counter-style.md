# Increment 418: NKo ordinal counter style

`nko-ordinal` is a positional NKo digit system with a final combining mark: after ordinary digit
substitution, values whose final digit is 1 append U+0307 COMBINING DOT ABOVE; all other values
append U+0323 COMBINING DOT BELOW. Its marker suffix is `" - "`.

Stylo's predefined counter-style tables now recognize `nko-ordinal`, and layout implements the
positional representation plus final-mark adjustment. Negative values keep the ASCII negative sign
used by positional counter formatting; the combining mark is selected from the final magnitude digit.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_nko_ordinal_counter_style`
- `test_accessibility_canonical_cjk_counter_style_names`
- `test_accessibility_chinese_counter_styles`

Remaining limitations:

- `nko-cardinal` is defined only in the separate Ready-made Counter Styles collection and remains
  unrecognized; its published symbol ordering differs from `nko-ordinal` and needs separate
  standards investigation before implementation.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
