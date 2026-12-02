# Increment 112: nontext input accessibility values

## Finding

Text inputs and textareas had live accessibility values, but nontextual input controls did not expose their current value in a form native assistive technologies can use. Sliders and spin buttons in particular need numeric values rather than serialized text: accesskit_macOS only exposes `AXValue` as a number when `numeric_value` is populated, and it exposes `AXMinValue`/`AXMaxValue` from the corresponding numeric minimum and maximum properties.

## Change

- Input layout snapshots now expose the live value for controls whose HTML value mode is `Value`.
  Textual controls still use the live `TextInput` content; nontextual controls clone the script-internal input value through the layout snapshot.
- Sliders and spin buttons serialize:
  - `numeric_value` through the input type's HTML number conversion;
  - `min_numeric_value` and `max_numeric_value` from `min`/`max`, with range defaults when attributes are absent;
  - no duplicate generic string value, because accesskit_macOS prioritizes a string value over the numeric value.
- Date/time/month/week inputs retain string values because their values are structured dates/times rather than scalar numbers in the accessibility tree.
- Dynamic value changes reuse the existing `value_changed` accessibility damage hook, so script updates reserialize without another rendering wake path.

## Verification

Release build on macOS arm64:

- `test_accessibility_numeric_and_nontext_input_values` passes. It covers range/number numeric value and bounds, date string value, and dynamic range mutation.
- Regression tests pass: form-control state, form-control roles, select values, and static text.

## Remaining gaps

- `numeric_value_step` is not yet serialized.
- Date/time controls do not yet expose structured AccessKit date/time values or step metadata.
- Range/number orientation and text selection/editing actions remain unresolved.
- Color input values are serialized as strings, but no color-specific accessibility object or action is implemented.
