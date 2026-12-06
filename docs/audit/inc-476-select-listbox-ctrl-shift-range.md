# inc-476: select listbox Ctrl+Shift range selection

Date: 2026-12-06

## Mechanism

Ctrl/Command+Shift+navigation in a multiple-select listbox now adds the traversed
option range without clearing existing non-contiguous selections. The range starts
at the option that had keyboard focus before the keypress and ends at the newly
focused option. Existing selections outside that range are preserved. Reversing
direction does not contract the added range; this matches the additive model rather
than unmodified Shift range replacement.

Unmodified Shift+navigation retains the existing behavior: it selects the contiguous
range from the selection anchor and replaces options outside that range.
Ctrl/Command+navigation without Shift still moves focus only.
Ctrl/Command+Shift+Space toggles the focused option, matching the explicit
toggle behavior of Ctrl/Command+Space; Shift does not suppress that chord.

The behavior is aligned with Mozilla bug 672810, whose regression test shows that
Ctrl+Shift+Arrow preserves an existing non-contiguous selection, selects each newly
traversed option, and does not deselect when moving back upward.

## Coverage

`test_select_multiple_ctrl_shift_extends_selection` verifies that Ctrl+Arrow focus
movement preserves the initial selection, repeated Ctrl+Shift+ArrowDown adds the
newly traversed options without dropping that selection, and Ctrl+Shift+ArrowUp
does not contract the additive range, and Ctrl+Shift+Space toggles the focused
option off and back on.

Separate-process regressions pass for unmodified Shift range selection,
Ctrl/Command focus movement and Space toggling, and ordinary keyboard navigation.

## Deferred

- Exact platform-native behavior for whether active descendant persists while
  blurred.
