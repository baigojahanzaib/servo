# Increment 467: select listbox keyboard scroll-into-view

Status: implemented and locally validated; prepared for review.

## Mechanism

Persistent select listboxes now scroll the keyboard-selected UA-shadow row into view after Home,
End, ArrowUp or ArrowDown activation. The scroll uses the existing CSSOM scroll-into-view machinery
with `auto` behavior and nearest block/inline alignment. The listbox container is passed as the
scroll container boundary, so bringing a row into view cannot scroll the surrounding page.

Rows are found by their `data-select-option-index` rather than child position. This keeps the
mechanism correct if future increments insert non-option rows such as optgroup labels or separators
between selectable options.

Pointer activation is unchanged: pointer input already targets a visible row. Programmatic selection
is also unchanged; this increment intentionally covers keyboard-driven selection only.

## Test

`test_select_listbox_keyboard_scrolls_selection_into_view` builds a three-row listbox with enough
options for overflow, captures the initial selected-row highlight color, presses End, verifies that
the final option is selected, and polls real screenshots until the selection highlight is visible in
the bottom row of the scrollport. The screenshot polling is deliberate: scroll and repainting are
asynchronous rendering results rather than immediate DOM mutations.

Regression coverage: the existing keyboard-navigation and pointer-row-activation tests pass after
the change.

## Deferred

- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- typing/typeahead;
- PageUp/PageDown;
- optgroup/separator rows;
- active descendant/focused-option exposure, if required by platform accessibility clients.
