# Increment 22 — drag-drop real-mouse discrimination: PARTIAL

Two real-mouse drags (xdotool mousedown + granular moves + mouseup over drop zone):

**Works**: drag initiation — real `dragstart` fires with a functional dataTransfer (`setData` succeeds, `effectAllowed=uninitialized` per spec).

**Broken**: session progression — `dragover`/`drop` never fire despite correct aim and slow granular pointer movement over the target.

**Gap analysis** (corrected after deeper dig): input plumbing DOES exist — `document_event_handler.rs` tracks `drag_gesture` and forwards every mousemove to `DragGesture::handle_mouse_move_event` with hit-test integration (lines 662-695). The spec state machine also exists (`drag/html_drag.rs` — full dragenter/dragover/drop dispatch logic). So both halves exist but don't produce events in practice — the defect is subtler than unwiring: candidates are (a) DragGesture/session progression logic dropping the session early (the `is_some_and` false-path clears the gesture), (b) hit-test results during drag missing what the session needs, (c) the session firing events at wrong targets. Next dig step: instrument `handle_mouse_move_event` + the html_drag session dispatch with eprintln and observe a real drag — 7-second repro loop with xdotool.

Verdict: drag-drop **PARTIAL** — initiation real, completion broken, both machinery halves present.
