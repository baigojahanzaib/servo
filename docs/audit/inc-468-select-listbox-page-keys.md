# Increment 468: select listbox PageUp/PageDown navigation

Status: implemented and locally validated; prepared for review.

## Mechanism

Persistent select listboxes handle plain unmodified PageUp and PageDown as keyboard selection
navigation. A page key targets the option one display-size worth of rows before or after the current
selection. If that target is disabled, navigation first scans onward in the page direction for an
enabled option, then falls back to the nearest enabled option inside the page range. This preserves
paged movement without landing on disabled options and without wrapping at either end.

When no option is selected, PageDown starts at the first enabled option and PageUp starts at the
last enabled option, matching the existing arrow-key edge behavior. Empty listboxes return no
navigation target. Page keys are consumed even at boundaries so the page does not scroll instead,
matching Home/End/arrow behavior.

## Test

`test_select_listbox_page_key_navigation` verifies that PageDown advances through a size-three
listbox one visible page at a time, skips a disabled page target using the fallback scan, stops at
the final option without wrapping, and PageUp reverses the movement to the first option.

## Deferred

- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- typing/typeahead;
- optgroup/separator rows;
- active descendant/focused-option exposure, if required by platform accessibility clients.
