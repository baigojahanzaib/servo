# inc-477: select listbox active descendant persists on blur

Date: 2026-12-06

## Mechanism

Keyboard focus state and the visual focus ring are now distinct for rendered
select-listbox rows. The internal `data-servo-select-focused-option` marker
continues to identify the keyboard-focused row after the select loses DOM focus,
so the serialized AccessKit active descendant persists across blur. The dotted
visual focus ring is still shown only while the select itself is focused.

This corrects the interpretation recorded in inc-474. Chromium evidence shows
`ListBoxSelectType::DidBlur` only clears change-tracking state; it does not
clear the active selection anchor/end. `ActiveSelectionEnd()` also remains a
meaningful stored option independently of DOM focus. Clearing Servo's active
descendant on blur therefore conflated visual focus-ring visibility with the
listbox's active descendant state.

## Coverage

`test_accessibility_select_listbox_active_descendant` now waits until the
accessibility tree focus leaves the listbox after blur and verifies that the
active descendant still identifies the last keyboard-focused option.

## Deferred

- Whether an initially never-focused multiple select should expose its first or
  last selected option as active descendant before interaction. Chromium's
  `ActiveSelectionEnd()` falls back to `LastSelectedOption()`, while Servo's
  keyboard-focus initialization currently chooses the first selected option when
  the control receives focus.
