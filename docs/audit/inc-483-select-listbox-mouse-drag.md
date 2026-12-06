# inc-483: select listbox mouse drag

Date: 2026-12-06

## Mechanism

Persistent listbox rows now begin selection on primary `mousedown` rather than
waiting for the compatibility `click` activation. The mousedown path resolves
the hit-test node through the shadow-inclusive row chain, activates the row
with the same plain/Shift/Ctrl-or-Command semantics as click activation, and
installs a drag gesture. While the primary button remains pressed, mouse movement
over another enabled row extends the contiguous selection from the stored mouse
anchor; single-selection listboxes instead move their single selection to the
dragged row.

The following click activation is suppressed because selection was already
applied on mousedown. This is necessary for correctness as well as timing:
without suppression, Ctrl/Command activation would toggle the row a second time
on mouseup.

Focus initialization no longer overwrites an existing valid mouse-selection
anchor. Because selection now happens before the focus event, overwriting the
anchor there caused the first Shift+click range to use the clicked row rather
than the first selected row as its anchor on the next Shift+click.

## Coverage

`test_select_multiple_mouse_drag_range_selection` verifies dragging from the
second row through the fourth row selects the contiguous row range after mouseup.
`test_select_listbox_mouse_drag_moves_selection` covers single-selection drag
movement, and `test_select_multiple_ctrl_click_toggles_once` covers the
click-suppression requirement. Focused regressions pass for Shift+click ranges,
ordinary row activation, keyboard focus/toggling, and Ctrl+Shift additive ranges.

## Deferred

Pointer autoscroll while dragging outside the visible listbox viewport remains
separate. Ctrl/Command-drag uses additive range extension and does not yet model
any subtractive drag mode that platform implementations may provide.
