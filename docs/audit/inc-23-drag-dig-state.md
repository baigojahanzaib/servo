# Increment 23 — drag-drop dig state: elimination chain for the next session

Static elimination complete; instrumentation is the next step. Chain:

1. `MouseMoveEvent` carries no button state — but `ConstellationInputEvent.pressed_mouse_buttons` is constellation-tracked and attached per event, and `primary_button_is_pressed()` reads it. In theory moves during a drag carry Primary.
2. `DragGesture::handle_mouse_move_event` kills the gesture if primary not pressed, else forwards to `HtmlDragHandler::moved(cx, hit_test_result, event)` (drag_gesture.rs:69-79).
3. `html_drag.rs` has the full spec session (dragenter/dragover/drop dispatch).
4. Observed behavior: dragstart fires (so at least the initiation threshold path saw a pressed move), but no dragover/drop ever — two consistent real-mouse trials.

**Hypotheses ranked**:
- (a) Constellation's pressed-button tracking goes stale/wrong after the first move — e.g. it clears on the same frame or miscounts when button events and moves interleave; first move initiates, subsequent moves lose state → gesture silently dropped (`*maybe_drag_gesture = None` in document_event_handler.rs:684-689 — no signal visible).
- (b) `HtmlDragHandler::moved` returns false early (hit-test shape mismatch — needs DomPosition flags?) killing the gesture on move 2.
- (c) Events fire but at wrong targets — least likely given listeners on the exact drop zone with bubbling.

**Execution-ready next step**: eprintln in `handle_mouse_move_event` (entry: pressed-state + handler variant), in the `*maybe_drag_gesture = None` clearing branch, and in `HtmlDragHandler::moved`/`released`. Build debug (~4min), xdotool drag over dndtest harness, read the log — one cycle discriminates a/b/c. Repro: launch http://localhost:8899/dndtest.html, drag blue box (193,238 real coords) to drop zone (250,365) with granular moves.
