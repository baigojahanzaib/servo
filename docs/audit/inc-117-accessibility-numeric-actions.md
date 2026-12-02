# Increment 117: numeric accessibility increment/decrement actions

## Finding

Sliders and spin buttons exposed numeric values, bounds, and steps, but did not declare AccessKit `Increment` or `Decrement` actions. On macOS those actions are what accesskit_macOS exposes as `accessibilityPerformIncrement` and `accessibilityPerformDecrement`, so assistive technology users could read a slider but not operate it.

A second structural issue sat underneath this: forwarded accessibility actions were only queued in layout. On a static page there was no input, timer, or DOM damage guaranteed to schedule the rendering update in which layout resolves the action target.

## Change

- Enabled, mutable sliders and spin buttons now declare `Increment` and `Decrement` when they have an allowed value step.
- Disabled controls do not declare the actions. `readonly` suppresses them for spin buttons, where the HTML readonly attribute applies; it does not suppress range sliders, where readonly does not apply.
- Accessibility action forwarding now wakes the script thread's rendering update path, so actions on static pages are processed instead of remaining queued in layout.
- `Increment`/`Decrement` execute the HTML `stepUp()`/`stepDown()` algorithm once. Execution rechecks mutability so a stale action cannot operate a control that became disabled or readonly after the action was serialized.
- If the step changed the value, the control fires `input` followed by `change`, matching a discrete user commit rather than a programmatic value assignment. Boundary no-ops do not fire events.

## Verification

Release build on macOS arm64:

- `test_accessibility_numeric_input_increment_decrement_actions` passes. It covers action exposure, disabled suppression, readonly-range applicability, increment, decrement, numeric tree updates, and input/change event ordering.
- Regression tests pass: click activation, clickable-role action exposure, numeric values, form-control state, select values, and static text.
- This increment also repairs a regression from static-text exposure: name-from-content aggregation now accepts `Role::Label` text children as well as raw `Role::TextRun` children, restoring link accessible names. The click test's post-navigation expectation is updated to the intentional static-text `Role::Label` exposure.

## Remaining gaps

- Slider orientation is not yet serialized.
- Spin-button keyboard editing semantics and text-selection actions remain unresolved.
- Numeric actions do not yet expose or use larger jump increments.
- `change` event timing for long-range drags remains controlled by the separate pointer-drag path.
