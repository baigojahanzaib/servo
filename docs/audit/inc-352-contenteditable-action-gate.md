# Increment 352: contenteditable action gate

## Finding

`servo#810` added editing actions for contenteditable hosts inside `update_form_control_properties_from_dom_element`, but that function returns immediately for elements which are neither native form controls nor range controls. A plain `<div contenteditable>` therefore exposed `contentEditable=true` and focus support without the advertised `SetValue` and `ReplaceSelectedText` actions needed to reach the editing implementation.

The earlier accessibility-action hang investigation was a false trail in this VM: the existing expand/collapse action test was stuck waiting for the test harness screenshot callback, not in constellation/script action delivery. With that harness wait temporarily bypassed, the action pipeline reached layout and script; contenteditable then failed earlier because the host did not advertise `SetValue`.

## Change

Contenteditable hosts now enter the same editing-state calculation as native text controls and range controls. The calculation still gates mutation actions on direct editable state, `disabled`, and `readonly`, so non-editable generic elements do not gain editing actions.

## Validation

- `test_accessibility_contenteditable_value_action` passed locally after temporarily bypassing the unrelated screenshot-readiness wait in the test harness; the resulting DOM text was `replacement`.
- The unmodified test harness cannot complete in this Linux VM because its screenshot callback never resolves. That harness/rendering issue is tracked separately and is not caused by this change.
- No native macOS validation was performed on this Linux VM.
