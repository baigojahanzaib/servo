# Increment 465: select listbox keyboard navigation

Status: implemented and locally validated; opened for review.

## Mechanism

Persistent select listboxes (`multiple` or `size != 1`) handle trusted/default-action `keydown`
navigation for plain unmodified Home, End, ArrowUp and ArrowDown. Arrow keys move relative to the
current selected option, skip disabled options, do not wrap, and are consumed even at boundaries so
the page does not scroll instead. Home and End select the first/last enabled option. Modified arrow
keys are deliberately left for future multiple-selection/range semantics rather than mapping them to
incorrect exclusive selection.

The implementation reuses `activate_shadow_option`, so keyboard selection performs the same
selection mutation, UA-row refresh and input/change notification path as pointer activation.

## Test

`test_select_listbox_keyboard_navigation` focuses a size-three listbox with a disabled middle
option and verifies ArrowDown skips it, ArrowUp skips it in reverse, End selects the final enabled
option, and Home selects the first enabled option.

## Deferred

- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- typing/typeahead;
- PageUp/PageDown;
- scrolling the newly selected row into view;
- optgroup/separator rows;
- accessibility exposure of UA rows.
