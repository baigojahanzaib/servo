# Increment 428: unknown counter-style fallback

## Finding

CSS counter style resolution falls back to decimal when a counter-style name is unknown. Servo's
predefined-style generator previously fell through to a historical zero-value representation for
unrecognized names, so `counter(n, not-a-real-style)` exposed `0` regardless of the counter value.
The same wrong fallback affected list markers using an unknown `list-style-type`.

Most value-dependent predefined styles are now implemented, so the remaining zero-value match was no
longer a placeholder for missing algorithms. Unknown names now return the decimal representation;
recognized symbolic bullet styles (`disc`, `circle`, `square`, and disclosure markers) intentionally
remain value-independent.

## Validation

`cargo check -p servo --no-default-features --features harfrust` and `test_accessibility_unknown_counter_style_falls_back_to_decimal` pass on Linux. The initial test absence for list markers was a test expectation issue: marker strings include the trailing suffix space.
