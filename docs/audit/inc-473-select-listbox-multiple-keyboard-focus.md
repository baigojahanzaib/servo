# inc-473: select listbox multiple keyboard focus

Date: 2026-12-06

## Mechanism

Multiple-selection listboxes now keep a keyboard-focused option independently of
the selected option set. The state stores the focused `HTMLOptionElement`, so it
follows DOM insertion/removal by identity rather than by a stale integer index.
When the select receives focus, the focus starts on the first selected option,
or the first enabled option when nothing is selected.

Ctrl/Command + navigation keys move this focus without changing selection.
Space toggles the focused option additively. Shift+navigation selects the
contiguous enabled range from the selection anchor to the newly focused option. Unmodified navigation retains the
native-select model in which selection moves with focus; pointer activation and
non-additive keyboard activation also update the focused option.

While the select itself is focused, the focused UA-shadow row receives a dotted
inset outline distinct from selection highlight. Blurring the control removes
that visual focus indicator.

## Coverage

`test_select_multiple_keyboard_focus_and_toggle` verifies that:

- Ctrl+Arrow navigation does not change the existing selection;
- Space adds the focused option without clearing existing selections;
- non-contiguous options can be added by repeated Ctrl+Arrow/Space; and
- toggling an already selected focused option removes only that option; and
- Shift+Arrow extends and contracts a contiguous selection range.

## Deferred

- Ctrl+Shift+Arrow behavior, which is currently consumed without changing
  focus or selection.
- Platform `aria-activedescendant`/focused-option exposure. The UA-shadow rows
  currently have no document-unique stable HTML ids, so visual focus is not yet
  serialized as active descendant state.
- Whether plain Space and Ctrl+Space should differ on platforms whose native
  select implementation distinguishes them; both currently toggle the focused
  option.
