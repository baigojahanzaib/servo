# Increment 404: inline `symbols()` counter styles

Inline `symbols()` counter styles now generate value-dependent counter representations instead of
always using their historical zero-value placeholder. Cyclic symbols repeat through every integer,
numeric symbols use the supplied digits as a positional base, alphabetic symbols use bijective
base-n notation, symbolic symbols repeat each glyph in groups, and fixed symbols map consecutive
values starting at one. Values outside a system's defined range fall back to decimal, matching the
`symbols()` function's absence of an explicit fallback descriptor.

Chromium accessibility-tree evidence for the covered mixed example produced `100`, `ab`, `++`,
`+`, and `y` in order; the Servo accessibility regression test asserts the same representations.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_generated_content_inline_symbols_counter_styles`

Remaining limitations:

- `@counter-style` rules still do not resolve custom names, descriptors, prefixes/suffixes,
  negative signs, ranges, additive systems, or `extends` into layout-time formatting.
- `symbols(fixed ...)` currently uses the default first value of one; the `symbols()` functional
  notation does not expose a way to specify another first value.
- Most predefined non-decimal counter styles still need value-dependent algorithms.
