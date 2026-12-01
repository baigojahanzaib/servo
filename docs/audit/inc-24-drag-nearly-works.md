# Increment 24 — drag-drop MAJOR correction: nearly fully works; only drop suppressed

Correcting increments 19b/22 with instrumented + harness-fixed evidence:

**The drag pipeline is ~95% functional** (real-mouse, fixed harness): dragstart + setData work; `drag` x41 fires; `dragover` reaches both body (x40) and drop-zone (x6) listeners; `dragenter` boundary events correct (x6); `dragend` fires on release. The earlier "dragover never fires" was a HARNESS dedup bug, not an engine defect.

**Residual single defect**: `drop` never fires because `current_operation` stays `DragOperation::None` at release. Narrowing chain (all verified by code reading):
- `compute_drag_operation` with effectAllowed="uninitialized" can NEVER yield None when reached — the compute path is never taken
- therefore `over_canceled` evaluates false despite the listener calling preventDefault() — either (a) cancellation isn't registering through `Event::fire`'s dispatch return in this path, or (b) the operation computation reads a different DataTransfer instance than the one the event carries (`data_transfer_for(cx, Mode::Protected)` per-fire vs stored `self.data_transfer`), so dropEffect writes land elsewhere
- drop fires only `if current_operation != None` in `released()` — correct gate, wrong input

**Narrowed further (same increment, final round)**: page-side verified — dropEffect write sticks (reads back "copy"), defaultPrevented=true. So cancellation AND the write both work from the page's view, yet the operation still computes None. The defect is definitively engine-internal: the operation computation in `moved()` reads effectAllowed/dropEffect from `self.data_transfer` while the page writes through per-fire mode-wrapper objects from `data_transfer_for(cx, Mode::Protected)` — prime suspect is instance-splitting (each fire creates a wrapper whose writes don't reach the stored transfer the computation reads). Alternative: the canceled check inverted after all. One instrumented eprintln round at the compute point closes it.

**Execution-ready next step: eprintln the fire-return + effectAllowed/dropEffect strings at the operation-computation point in `moved()` (html_drag.rs ~line 320-350) — one build cycle discriminates (a) vs (b). Both are small fixes. This is a lane-scale closer for a complete interaction primitive.
