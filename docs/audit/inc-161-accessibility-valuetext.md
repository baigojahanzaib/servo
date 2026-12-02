# Increment 161: `aria-valuetext`

## Finding

Servo exposed numeric range values but omitted `aria-valuetext`, so sliders and spin buttons could not provide human-readable value descriptions such as sizes or severity labels.

## Change

Range controls now serialize non-empty `aria-valuetext` as their AccessKit string value while retaining numeric value metadata. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_valuetext` covers initial serialization and dynamic mutation on a native range input.

## Remaining gaps

This does not implement custom slider numeric ARIA value fallback or validate role-specific use.
