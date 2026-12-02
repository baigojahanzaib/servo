# Increment 150: accessibility live-region priority

## Finding

Servo mapped live-region landmark roles such as `status`, but did not serialize `aria-live`, so assistive technology could not tell whether updates should be polite, assertive, or off.

## Change

Recognized `aria-live` tokens now map to AccessKit `Live::{Off, Polite, Assertive}`. Invalid tokens remain absent; removing the attribute clears the override.

## Verification

`test_accessibility_aria_live` covers initial polite state, dynamic mutation to assertive, and removal.

## Remaining gaps

AccessKit serialization alone does not prove every platform adapter announces live-region changes; macOS announcement behavior needs real VoiceOver verification. `aria-atomic`, `aria-relevant`, and live-region container semantics remain unimplemented.
