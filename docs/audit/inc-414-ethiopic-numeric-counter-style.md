# Increment 414: Ethiopic numeric counter style

`ethiopic-numeric` is a value-dependent positive integer system, not an alphabetic, additive, or
positional digit substitution. Decimal digits are grouped in pairs from the least significant digit.
Each pair contributes Ethiopic tens/units digits, with one digits removed for the most-significant
group and for odd-indexed groups. Odd-indexed nonzero groups append `፻` (hundred); even-indexed
groups after group zero append `፼` (ten thousand), including originally zero-valued groups.

Layout now implements that normative grouping algorithm directly. Zero and negative values fall back
to ASCII decimal because the style is defined only for positive nonzero numbers.

Chromium CDP accessibility evidence used for validation:

- 1 → `፩`
- 100 → `፻`
- 111 → `፻፲፩`
- 1000 → `፲፻`
- 78010092 → `፸፰፻፩፼፺፪`

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_ethiopic_numeric_counter_style`
- `test_accessibility_predefined_additive_counter_styles`
- `test_accessibility_predefined_iroha_counter_styles`

Remaining limitations:

- Complex CJK informal/formal counter styles still need value-dependent grouping algorithms.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
