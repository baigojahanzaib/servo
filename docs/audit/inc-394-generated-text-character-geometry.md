# Inc 394: Generated Text Character Geometry

## Mechanism

Generated pseudo-element text is exposed as a single concatenated accessibility value, but each
independent CSS `content` item can restart its layout character range at zero. DOM text character
geometry therefore cannot be reused directly: exact fragment-range splicing would either reject
multi-item generated content or place later items at overlapping offsets.

`process_generated_text_character_geometry_request` now handles pseudo-element text separately. It
collects matching text fragments in fragment-tree order, concatenates their per-fragment glyph
geometry in that same order, and offsets each fragment by its horizontal position relative to the
first inline origin. This matches the order used when extracting the concatenated generated text.
The conservative restrictions from DOM text geometry remain: complex grapheme shaping and vertically
separated wrapped lines leave geometry unset rather than exposing incorrect offsets.

Generated virtual nodes are also added directly to accessibility updates when their value, bounds, or
character geometry changes. They have no corresponding DOM node and are not independently traversed,
so merely marking them dirty was insufficient to serialize same-presence generated-text mutations.

## Validation

- `cargo check -p servo --no-default-features --features harfrust` passes on Linux.
- `test_accessibility_generated_content_character_geometry` passes and verifies ordered positions,
  positive widths, and agreement with generated-text bounds.
- `test_accessibility_generated_content_multi_item_and_transform` now verifies geometry across
  adjacent independent string items.
- `test_accessibility_generated_content_dynamic_text_update` verifies that changing generated text
  while preserving pseudo-element presence updates the exposed node in place.
- `test_accessibility_list_marker_text` passes, covering the marker path that uses the same
  generated-text geometry mechanism.

## Remaining limitations

- Geometry is withheld for generated text requiring complex grapheme shaping and for generated text
  wrapped across multiple lines.
- Replaced generated content and image list markers are still not represented as embedded objects.
- Numeric list markers still reflect Servo's layout counter implementation, which does not implement
  general counter values.
