# Increment 114: numeric input step metadata

## Finding

Sliders and spin buttons exposed numeric values and bounds, but not their allowed step. Assistive technologies use step metadata to describe and perform meaningful increments/decrements; without it, a range with `step=5` is indistinguishable from a continuous range.

## Change

Input layout snapshots now expose the HTML allowed-value-step calculation, and slider/spin-button accessibility nodes serialize it as AccessKit `numeric_value_step`. Controls with `step=any` clear the property, matching the HTML semantics that no step granularity applies. Step attribute mutations reuse the existing attribute damage path and reserialize the control.

## Verification

Release build on macOS arm64:

- `test_accessibility_numeric_and_nontext_input_values` passes with initial `step=5`, dynamic `step=10`, and dynamic value coverage.
- Regression tests pass: form-control state, form-control roles, and select values.

## Remaining gaps

- accesskit_macOS currently has no consumer mapping for step metadata, so this is primarily cross-platform completeness rather than a visible macOS attribute.
- Slider orientation and increment/decrement actions remain unresolved.
- Date/time controls still lack structured step exposure.
