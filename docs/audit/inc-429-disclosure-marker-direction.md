# Increment 429: disclosure marker direction

## Finding

`disclosure-closed` is direction-sensitive: left-to-right contexts use U+25B8 while right-to-left
contexts use U+25C2. Servo always generated U+25B8. Marker generation now uses the marker style's
inline direction to select the correct glyph. `disclosure-open` remains direction-independent.
Directional selection is threaded through predefined and custom counter-style resolution, so both
list markers and direct `counter(..., disclosure-closed)` generated content use the element's
inline direction.

## Validation

`cargo check -p servo --no-default-features --features harfrust` and `test_accessibility_disclosure_closed_marker_direction` pass on Linux.
