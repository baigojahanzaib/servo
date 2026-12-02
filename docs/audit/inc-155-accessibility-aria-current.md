# Increment 155: `aria-current`

## Finding

Servo omitted `aria-current`, so navigation and step UIs could not expose which item represents the current page, location, date, time, or step.

## Change

Elements now serialize AccessKit `AriaCurrent` state for the standard tokens. Unknown non-empty tokens use the ARIA fallback of true; empty or absent values expose no state. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_current` covers a page token, unknown-token fallback, and dynamic mutation to a step token.

## Remaining gaps

This serializes state but does not verify VoiceOver's spoken output. Platform-specific mappings may need adjustment once macOS VoiceOver validation is possible.
