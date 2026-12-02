# Increment 146: accessibility ARIA expanded and toggle states

## Finding

Servo exposed native checkbox/radio checkedness, but did not serialize explicit `aria-expanded`, `aria-checked`, or `aria-pressed` values. These states are prerequisites for common ARIA disclosure, toggle-button, checkbox, radio, switch, and tab patterns.

## Change

Accessibility serialization now maps recognized `aria-expanded` values to AccessKit's optional expanded state and maps `aria-checked`/`aria-pressed` to AccessKit `Toggled::{False, True, Mixed}`. Invalid or `undefined` tokens remain absent rather than being guessed.

Native checkbox/radio checkedness still wins for native inputs. The form-control update no longer clears ARIA toggle state for non-checkable controls before the generic ARIA serialization can represent it; removal of the ARIA attributes clears the state generically.

## Verification

`test_accessibility_aria_toggle_states` covers initial mixed/expanded serialization, dynamic true/false mutation, and removal. Existing form-control checkedness regression coverage verifies that native checked state remains intact.

## Remaining gaps

The ARIA role safe-list still omits most interactive roles because several role-specific properties and keyboard/action semantics remain incomplete. `aria-selected`, native input indeterminate mixed state, and role-specific validation of whether a state is applicable remain follow-ups.
