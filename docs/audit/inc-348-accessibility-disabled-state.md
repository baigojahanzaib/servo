# inc-348: accessibility disabled state

Status: fixed and validated end-to-end on Linux AT-SPI.

## Concrete defect

The inc-347 end-to-end AT-SPI validation fixed focusability but exposed a
separate native-disablement defect in `/home/ubuntu/wltest/inc347-atspi.txt`:
`push button 'Disabled action'` omitted `focusable` as intended, but still
reported `enabled,sensitive`. In the same tree, `entry 'Disabled input'`
correctly omitted `enabled`/`sensitive`.

The mismatch came from Servo's accessibility tree construction: native disabled
state was populated only in the form-control path used by `input`, `textarea`,
and `select`. Native `<button disabled>` was not part of that path, so its
AccessKit node never received the disabled flag. The path also used only the
element's direct `disabled` attribute rather than the layout-safe computed
`ElementState::DISABLED`, missing fieldset-inherited disablement.

## Fix

Expose disabled state generically for every element using:

- computed `ElementState::DISABLED`, which includes inherited `<fieldset>`
  disablement; or
- `aria-disabled="true"`, which is an accessibility semantic even when it does
  not remove DOM focusability.

Reuse the same classification for form-control action masking and native click
activation. This keeps the important distinction that native disablement removes
DOM focusability while `aria-disabled` alone does not.

Regression coverage extends
`test_accessibility_focus_actions_for_focusable_elements` with direct native
disablement, fieldset-inherited disablement, ARIA disablement, dynamic
re-enablement, and the distinction that `aria-disabled` remains focusable.
