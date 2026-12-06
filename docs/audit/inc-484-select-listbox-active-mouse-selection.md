# inc-484: select listbox active mouse selection design

Date: 2026-12-06

## Chromium evidence

Chromium legacy listboxes start selection on `mousedown`, start selection
autoscroll on pressed mouse movement even when the pointer is not over an
option, and defer the final change notification until mouse release or until
autoscroll stops.

Chromium mouse dragging is stateful rather than a simple always-select range:

- `UpdateSelectedState` saves the pre-gesture selection.
- Ctrl/Command activation on an already selected option sets
  `active_selection_state_` false, so dragging deselects the dragged range.
- Otherwise dragging selects the dragged range.
- `UpdateListBoxSelection` applies that active state between anchor and end.
- Outside the active range it restores the cached pre-gesture state rather than
  blindly preserving or clearing existing selections.
- Single-selection listboxes move both active anchor and end to the dragged
  option and deselect others.

Relevant upstream implementation evidence was inspected in Chromium
`third_party/blink/renderer/core/html/forms/select_type.cc` on 2026-12-06.

## Gap after inc-483

Servo now has mousedown selection and basic drag extension, but drag extension
always selects the range, does not restore the cached pre-gesture selection
outside a contracting range for additive drags, does not model subtractive
Ctrl/Command drags, sends change notifications during the drag rather than on
release, and has no autoscroll controller integration.

## Planned mechanism

Track a mouse-selection gesture on the select: active anchor, active end,
whether the gesture selects or deselects, and the pre-gesture option selectedness.
During drag, apply the active state inside the anchor/end range and restore the
cached state outside it. Defer change notification until release. Keep keyboard
and click behavior unchanged. Autoscroll remains a separate follow-up unless a
small integration point already exists.
