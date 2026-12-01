# Increment 25 — drag defect cornered to single mechanism: canceled flag doesn't survive dispatch

Instrumented end-to-end discrimination (dragdig series, real mouse):

**Facts established**:
- `cancelable=true` on the dragover events — correct construction
- page listener calls `preventDefault()` and reads `defaultPrevented=true` INSIDE the listener — the canceled flag IS set during listener execution
- yet at dispatch end, engine-side `DefaultPrevented()` reads **false** — the flag vanishes between listener execution and dispatch return
- therefore `fire_drag_event` returns not-canceled, `current_operation` stays None, drop never fires — the complete causal chain for the only residual drag defect

**What this means**: the defect is NOT in drag logic at all — the drag state machine is correct end-to-end. The bug is in the event dispatch pipeline: something clears (or fails to preserve) the canceled flag between listener execution and the `!self.DefaultPrevented()` return in `dispatch_inner` — for these events. Candidates: an inner re-dispatch/clone in the DragEvent path, flag cleanup ordering, or listener-invocation using a divergent event handle. Either way it's a narrow, high-value defect — cancellation not propagating would affect EVERY cancelable-event feature (beforeunload, keydown default prevention, dragdrop, wheel/touch scrolling behavior) — worth checking whether the vanish is drag-specific or global.

**Global-cancellation test result (same increment)**: cancellation works PERFECTLY for normal events — checkbox click preventDefault correctly blocks the toggle (checked=false vs control=true), keydown cancellation propagates. **The vanish is drag-specific** — the defect lives in the DragEvent dispatch path, not global dispatch. Since drag events use the same `Event::fire` → dispatch_inner path as everything else, the divergence must be in what else the drag machinery does around the dispatch — prime remaining suspect: something in the drag session re-uses or re-initializes event objects (`init_event` clears the canceled flag per spec at line 195), or the multiple rapid-fire dispatches interleave state on shared objects. Next step: eprintln the event object identity (pointer) + flag state at listener-time vs return-time inside one dispatch — or read exactly how DragEvent::new initializes vs the firing path.
