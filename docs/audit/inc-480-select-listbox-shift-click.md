# inc-480: select listbox Shift-click ranges

Date: 2026-12-06

## Chromium evidence

Chromium listboxes pass the platform multiple-selection modifier and Shift
state separately into `HTMLSelectElement::updateSelectedState`. Shift selects a
contiguous range rather than toggling the clicked option. It also takes
precedence over Ctrl/Command because Chromium's `multiSelect` flag is
explicitly `multi && !shift` while `shiftSelect` is `multiple && shift`.

Chromium initializes an unset mouse-selection anchor from the first selected
option before changing the clicked option. If nothing was selected, the clicked
option becomes the anchor. Shift-clicking afterward changes the active end but
does not move the anchor, and Chromium deselects options outside the
anchor-to-end range.

## Mechanism

Persistent multiple listboxes now handle Shift+click as range selection through
the existing retained selection-anchor state:

- the first Shift-click uses the first selected option as the initial anchor,
  or the clicked option when nothing is selected;
- the clicked option becomes the active end without moving the anchor;
- enabled options in the anchor-to-end range are selected and options outside
  the range are cleared;
- disabled options remain unselected;
- Ctrl/Command+Shift+click follows the Shift range path rather than the
  additive toggle path.

Plain click and Ctrl/Command+click behavior are unchanged.

## Coverage

`test_select_multiple_shift_click_range_selection` verifies initial-anchor
selection, contraction toward an unmoved anchor, plain-click anchor replacement,
and reverse-direction range selection.

## Deferred

Chromium begins mouse range selection on `mousedown` and extends it during
drag/autoscroll. Servo currently performs row activation through the click
activation path because persistent listbox rows live in a closed UA shadow
tree; drag selection and exact mousedown timing remain separate work.
