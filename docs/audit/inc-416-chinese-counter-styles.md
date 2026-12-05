# Increment 416: Chinese counter styles

Chinese informal and formal counter styles use 4-digit decimal groups. Within each nonzero group,
nonzero digits receive digit markers for thousands/hundreds/tens, trailing zeros vanish, and internal
consecutive zeros collapse to one `零`. Informal styles additionally omit the leading `一` in each
group value from 10 through 19. Groups receive `万`/`萬`, `亿`/`億`, or `万亿`/`兆` markers, and a
single zero digit separates lower nonzero groups when an intervening group is empty or the lower
group has leading zeroes.

Layout now implements that grouping algorithm directly for:

- `simp-chinese-informal`
- `simp-chinese-formal`
- `trad-chinese-informal`
- `trad-chinese-formal`
- `cjk-ideographic` (traditional-informal alias)

Because CSS counter values are signed 32-bit integers here, every representable value already lies
inside the specification's optional extended ±10^16 range; implementing the extended grouping
algorithm therefore also covers the required limited range.

Chromium CDP accessibility evidence used for validation:

- simplified informal 101 → `一百零一`
- simplified informal 1010 → `一千零一十`
- simplified informal 100010001 → `一亿零一万零一`
- simplified formal -1111 → `负壹仟壹佰壹拾壹`
- traditional formal 101 → `壹佰零壹`
- `cjk-ideographic` 10000 → `一萬`
- traditional informal 10 → `十`

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_chinese_counter_styles`
- `test_accessibility_cjk_limited_counter_styles`
- `test_accessibility_ethiopic_numeric_counter_style`

Remaining limitations:

- Newer canonical aliases `simp-chinese` and `trad-chinese` are absent from the current stylo
  predefined-style table; only the legacy spellings above are recognized.
- Counter-style lookup remains document-global rather than shadow-tree scoped.
