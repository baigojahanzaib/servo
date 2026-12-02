# Increment 143: accessibility ARIA control states

## Finding

Form-control accessibility state reflected native `required`, `readonly`, `disabled`, and `placeholder` attributes, but not their ARIA equivalents. ARIA-authored controls and augmented native controls therefore lost state used by assistive technology.

## Change

Form controls now honor `aria-required`, `aria-readonly`, and `aria-disabled` when set to true, alongside native semantics. `aria-placeholder` is used as placeholder text when no native placeholder exists.

## Verification

Release build on macOS arm64: `test_accessibility_aria_control_states` verifies initial required/read-only/placeholder serialization and dynamic aria-disabled mutation.

## Remaining gaps

Native constraint-validation invalid state remains unimplemented. ARIA state support elsewhere is still selective rather than the complete ARIA attribute matrix.
