# Increment 415: limited Japanese and Korean counter styles

Japanese and Korean longhand counter styles in the required -9999..9999 range are place-value
systems. Nonzero thousands/hundreds/tens contribute an optional digit plus a place marker, zero
places are omitted, and the final nonzero units digit is appended. Informal Japanese and informal
Korean Hanja omit the leading `一` before `十`, `百`, and `千`; formal styles and Korean Hangul
retain it.

Layout now implements these five stylo-recognized predefined styles through one shared limited-range
place-value formatter:

- `japanese-informal`
- `japanese-formal`
- `korean-hangul-formal`
- `korean-hanja-informal`
- `korean-hanja-formal`

Negative values use the appropriate Japanese or Korean negative prefix. Zero uses each style's zero
digit. Values outside -9999..9999 fall back through `cjk-decimal`, matching the required
limited-range algorithm.

Chromium CDP accessibility evidence used for validation:

- Japanese informal 1111 → `千百十一`
- Japanese formal 1111 → `壱阡壱百壱拾壱`
- Korean Hangul formal 1111 → `일천일백일십일`
- Korean Hanja informal -1111 → `마이너스 千百十一`
- Korean Hanja formal 10 → `壹拾`
- Japanese informal 10000 → `一〇〇〇〇`

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_cjk_limited_counter_styles`
- `test_accessibility_ethiopic_numeric_counter_style`
- `test_accessibility_predefined_additive_counter_styles`

Remaining limitations:

- Current stylo predefined-style tables only recognize the legacy names above, not the newer
  canonical aliases `japanese`, `korean-hangul`, or `korean-hanja`.
- Chromium optionally extends Korean styles beyond ±9999 with group markers; this implementation
  follows the required limited-range fallback.
- Simplified/traditional Chinese informal/formal styles use a different zero-collapsing group
  algorithm and remain unimplemented.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
