# Increment 131: accessibility role descriptions

## Finding

`aria-roledescription` was not serialized. accesskit_macOS exposes AccessKit role descriptions through macOS accessibility, so custom controls lost their author-provided role vocabulary.

## Change

Nonempty `aria-roledescription` values now serialize as AccessKit `role_description`; missing or empty values clear the property. Dynamic mutations use the existing attribute-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_role_description` covers initial exposure and dynamic mutation.

## Remaining gaps

Text attributes/range geometry, full ARIA role expansion, and select option ownership remain open.
