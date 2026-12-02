# Increment 142: accessibility aria-invalid

## Finding

Form controls exposed values, state, orientation, names, and selection metadata, but `aria-invalid` was not serialized. macOS accessibility clients therefore could not announce spelling/grammar/general invalid state.

## Change

Elements now serialize `aria-invalid` into AccessKit invalid state. `spelling` and `grammar` map to their dedicated values, explicit `false` or absence clears the property, and other values use ARIA's true fallback behavior.

## Verification

Release build on macOS arm64: `test_accessibility_aria_invalid` verifies initial spelling state and dynamic mutation to grammar.

## Remaining gaps

Native constraint-validation invalid state is not yet serialized when no explicit ARIA attribute is present. Servo does not currently implement spellchecking, so no automatic spelling/grammar ranges exist.
