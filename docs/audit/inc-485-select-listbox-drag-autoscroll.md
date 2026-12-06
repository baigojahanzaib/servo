# inc-485: select listbox drag autoscroll design

Date: 2026-12-06

## Chromium evidence

Chromium legacy listboxes autoscroll during mouse-drag selection. Evidence
from `third_party/blink/renderer/core/html/forms/select_type.cc` and
`third_party/blink/renderer/core/page/autoscroll_controller.cc` on
2026-12-06:

- `mousedown` on a listbox option calls `SetMouseDownMayStartAutoscroll`.
- Every pressed `mousemove` over the select calls
  `AutoscrollController::StartAutoscrollForSelection` with the select's
  layout object.
- The autoscroll controller ticks on the animation frame. Each tick:
  - `CalculateAutoscrollDirection` derives a scroll direction from the last
    known mouse position relative to the scrollable box (non-zero when the
    pointer is outside the box edge).
  - If the previous tick scrolled, `UpdateSelectionForMouseDrag` re-hit-tests
    at the unchanged mouse position, so the selection end follows the rows
    scrolling underneath the stationary pointer.
  - `LayoutObject::Autoscroll` scrolls the box toward the pointer by an
    amount proportional to the distance outside the edge.
- `mouseup` stops the autoscroll controller; the deferred change notification
  is dispatched during mouseup or after autoscroll stops.
- Autoscroll inherently stops when the mouse is released even without further
  events: the tick checks `MousePressed()` and stops itself.

## Gap after inc-484

Servo drag selection only extends when the pointer hit-tests an option row.
When the pointer leaves the listbox vertically, no further selection or
scrolling occurs, so users cannot drag-select beyond the visible rows of a
persistent listbox.

## Planned mechanism (Servo-adapted)

Servo has no per-frame autoscroll controller, and script cannot hit-test at
arbitrary points. The behaviorally equivalent adaptation:

- The drag handler already receives every pressed mousemove with hit-test
  results including `point_in_frame`.
- On mousemove during an active listbox drag:
  - If the hit node maps to a shadow option row, run the normal drag logic
    and deactivate autoscroll.
  - Otherwise compare `point_in_frame.y` with the select host's bounding
    client rect. Above the top edge: direction up. Below the bottom edge:
    direction down. Inside the vertical extent: no autoscroll.
- Autoscroll state lives on the select element: direction, active selection
  state, cached post-mousedown selection, and an active flag cleared on
  release/disconnect.
- While active, a repeating `RunStepsAfterTimeout` timer tick (fixed cadence)
  marches the active end index one row per tick in the autoscroll direction
  and reuses `drag_shadow_option_to`, which applies the active selection
  state, restores cached selection outside the contracted range, and scrolls
  the end row into view — producing the scroll. The tick reschedules itself
  until the active flag clears or the end reaches the first/last row.
- Release clears the active flag; the deferred notification logic of inc-484
  is unchanged, matching Chromium's mouseup-time dispatch.

## Deliberate divergences from Chromium

- Fixed cadence (one row per tick) rather than distance-proportional scroll
  speed. Chromium scrolls faster the further the pointer is outside the edge.
  The marching-end model cannot reproduce per-pixel scroll speed because it
  scrolls row-wise through scroll-into-view.
- Selection marches row-wise rather than re-hit-testing at the pointer. The
  visible outcome is equivalent: rows pass under the selection end as the
  listbox scrolls, in the same order.
- Horizontal autoscroll is not implemented; persistent listboxes scroll
  vertically.

## Implementation outcome (2026-12-06)

Implemented as designed:

- `SelectListboxDragHandler::moved` now handles every pressed mousemove: hit
  option rows run normal drag logic and clear autoscroll; anything else updates
  autoscroll state by comparing `point_in_frame.y` against the select host's
  border box (layout query, matching Chromium's per-mousemove lifecycle
  update).
- Autoscroll state lives on the select element with a generation counter so
  stale timer chains from a previous or cleared gesture die instead of
  double-marching.
- `SelectListboxAutoscrollCallback` is a dedicated `OneshotTimerCallback`
  variant following the EventSource pattern. Each tick marches the active end
  one row in the autoscroll direction through `drag_shadow_option_to` — which
  applies the inc-484 active-state/cached-restoration semantics and scrolls
  the end row into view — then reschedules at a fixed 50 ms cadence. The chain
  stops at the first/last row, on disconnect, on release, or when the pointer
  re-enters the vertical extent of the listbox.
- Release clears autoscroll state before the inc-484 deferred notification
  comparison, so `input`/`change` fire exactly once after the gesture.

Regression coverage: `test_select_multiple_drag_autoscroll_extends_selection`
drags below a 30-row listbox with four visible rows, verifies the selection
marches beyond the visible rows, verifies no notification fires during the
drag, verifies exactly one input/change pair after release, and verifies the
selection does not extend further after release. All inc-483/484 drag and
selection regressions pass.

Upward autoscroll uses the symmetric `checked_sub` path and is covered by
inspection rather than a dedicated test.
