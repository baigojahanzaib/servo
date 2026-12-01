# Increment 22 — drag-drop real-mouse discrimination: PARTIAL, gap pinpointed

Two real-mouse drags (xdotool mousedown + granular moves + mouseup over drop zone):

**Works**: drag initiation — real `dragstart` fires with a functional dataTransfer (`setData` succeeds, `effectAllowed=uninitialized` per spec).

**Broken**: session progression — `dragover`/`drop` never fire despite correct aim and slow granular pointer movement over the target.

**Gap pinpointed**: the spec processing model IS implemented (`components/script/drag/html_drag.rs` — full state machine with dragenter/dragover/drop dispatch logic) but nothing outside `drag/` references it: document/input-event handling never forwards subsequent pointer moves to the active DragSession. The session initiates then goes deaf. Dig entry point: mousemove/mouseup processing in document input handling needs to route to the active drag session — likely lane-scale plumbing since the state machine itself is complete.

Verdict: drag-drop **PARTIAL** — initiation real, completion unwired. Revises increment 19b's presumed-implemented downward.
