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

## Implementation outcome (2026-12-06)

Implemented Chromium-aligned active mouse selection:

- `mouse_down_shadow_option` computes the active selection state up front:
  Ctrl/Command on an already-selected option begins a subtractive drag; all
  other gestures select. Both shift-click and drag run with notifications
  suppressed.
- `drag_shadow_option_to` applies the active state inside the anchor/end range
  and restores the post-mousedown cached selection outside it during
  contraction.
- The drag handler captures `initial_selection` before mousedown and
  `cached_selection` after mousedown (matching Chromium, which caches the state
  when the anchor is set after the initial mousedown mutation).
- `finish_mouse_selection_drag` on mouse release compares current selectedness
  to the initial pre-gesture state and sends the deferred `input`/`change`
  notification only if the selection actually changed.
- Autoscroll remains unimplemented; it requires integration with Servo's
  scrolling/input behavior and is a separate follow-up.

Regression coverage added in `components/servo/tests/embedder_controls.rs`:

- `test_select_multiple_ctrl_drag_restores_contracted_selection` — Ctrl-drag
  extending then contracting restores cached selectedness outside the final
  range.
- `test_select_multiple_ctrl_drag_deselects_from_selected_anchor` —
  Ctrl-drag from an already selected option deselects the dragged range.
- `test_select_listbox_mouse_selection_notifies_on_release` — a single-select
  listbox row click produces exactly one `input` then `change` event pair,
  observed after release.

Test harness note: the user-interaction task that carries the deferred
notification runs after the input-event task completes; tests must pump the
script event loop (one `evaluate_javascript` round trip is sufficient) before
reading `events.join(',')`. The first notification test initially failed only
because the harness read the result before the queued task ran.
