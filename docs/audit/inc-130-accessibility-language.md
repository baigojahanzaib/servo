# Increment 130: accessibility language

## Finding

Elements did not serialize HTML `lang` into AccessKit. accesskit_macOS exposes node language through `NSAccessibilityLanguageTextAttribute`, so macOS speech and braille clients lacked pronunciation/language metadata.

## Change

Elements with a nonempty `lang` attribute now serialize that tag as AccessKit `language`; missing or empty values clear the property. Following AccessKit semantics, only the element declaring the language carries the property because accessibility-tree descendants inherit it.

## Verification

Release build on macOS arm64: `test_accessibility_language` covers initial language exposure, absence without `lang`, and dynamic mutation.

## Remaining gaps

- `xml:lang` precedence and primary language subtag normalization are not implemented.
- Font, decoration, color, alignment, and per-character text attributes remain unimplemented.
