# Increment 157: `aria-keyshortcuts`

## Finding

Servo omitted `aria-keyshortcuts`, so controls could not expose their keyboard activation shortcuts to assistive technology.

## Change

Elements now serialize non-empty trimmed `aria-keyshortcuts` values into AccessKit keyboard shortcut hints. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_keyshortcuts` covers initial serialization and dynamic mutation.

## Remaining gaps

This exposes author-provided hints only; it does not derive shortcuts from access keys or validate key syntax.
