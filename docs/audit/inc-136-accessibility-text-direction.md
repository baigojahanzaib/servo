# Increment 136: accessibility text direction

## Finding

Static text did not expose text direction. AccessKit consumers require `text_direction` in order to interpret character positions and hit-test text ranges, so even complete position geometry would be ignored without this property.

## Change

Text accessibility nodes now serialize physical text direction from the parent writing mode and bidi direction: horizontal LTR/RTL and vertical top-to-bottom/bottom-to-top. Vertical writing modes are disabled by default in Servo at present, so verification covers horizontal directions.

## Verification

Release build on macOS arm64: `test_accessibility_text_direction` covers horizontal LTR and RTL text.

## Remaining gaps

Character positions and widths remain unimplemented; dynamic direction mutation depends on the parent-derived text-attribute damage propagation introduced separately.
