# inc-347: accessibility focus actions

Status: fixed and validated end-to-end on Linux AT-SPI.

## Concrete defect

The broad Linux AT-SPI fixture `/home/ubuntu/wltest/a11ywide.html` exposed native
web controls with correct roles and state, but ordinary focusable controls did
not expose AT-SPI `focusable`. Examples from
`/home/ubuntu/wltest/inc345-atspi-feather.txt` before the fix:

- `push button 'Normal action'` had no `focusable` state;
- `link 'Current link'` had no `focusable` state;
- `combo box 'Select input'` had no `focusable` state;
- text inputs did expose `focusable` only because the text-control path special-cased them.

AccessKit determines AT-SPI focusability from support for `Action::Focus`.
Servo only advertised that action for the root web area and text controls. It
did not advertise focus support for the ordinary HTML focusable-area set:
links with `href`, buttons, non-hidden inputs, selects, textareas, iframes,
dialogs, summary disclosure controls, editing hosts, draggable elements, and
elements with a valid `tabindex`.

## Fix

Add layout-safe focusable-area classification to accessibility tree construction
and advertise `Action::Focus` for those elements. Native disablement uses the
layout element's computed `ElementState::DISABLED`, so controls disabled through
a fieldset are not incorrectly exposed as focusable. The form-control update no
longer clears focus support from non-text controls while applying text-editing
actions.

This deliberately does not treat ARIA roles as focusability. A `role="button"`
element without `tabindex` remains non-focusable, matching DOM behavior;
`tabindex="-1"` is focusable because it is programmatically/click focusable even
though it is outside sequential keyboard navigation.

Regression coverage:
`test_accessibility_focus_actions_for_focusable_elements` covers link, button,
checkbox, select, textarea, positive/negative tabindex, contenteditable,
native-disabled exclusion, and dynamic re-enablement.

## End-to-end validation

Exact release validation on the broad fixture is in
`/home/ubuntu/wltest/inc347-atspi.txt`:

- `link 'Current link'` now exposes `focusable`;
- `push button 'Normal action'` now exposes `focusable`;
- `combo box 'Select input'` now exposes `focusable`;
- `push button 'Disabled action'` does not expose `focusable`;
- text inputs retain `focusable` plus their existing editable/read-only states.

The same validation exposed a pre-existing separate defect: the disabled native
button still omitted AT-SPI `enabled`/`sensitive` removal because button elements
did not populate AccessKit disabled state at all. That follow-up is inc-348.
