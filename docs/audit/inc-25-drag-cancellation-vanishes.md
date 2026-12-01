# Increment 25 — drag defect cornered to single mechanism: canceled flag doesn't survive dispatch

Instrumented end-to-end discrimination (dragdig series, real mouse):

**Facts established**:
- `cancelable=true` on the dragover events — correct construction
- page listener calls `preventDefault()` and reads `defaultPrevented=true` INSIDE the listener — the canceled flag IS set during listener execution
- yet at dispatch end, engine-side `DefaultPrevented()` reads **false** — the flag vanishes between listener execution and dispatch return
- therefore `fire_drag_event` returns not-canceled, `current_operation` stays None, drop never fires — the complete causal chain for the only residual drag defect

**What this means**: the defect is NOT in drag logic at all — the drag state machine is correct end-to-end. The bug is in the event dispatch pipeline: something clears (or fails to preserve) the canceled flag between listener execution and the `!self.DefaultPrevented()` return in `dispatch_inner` — for these events. Candidates: an inner re-dispatch/clone in the DragEvent path, flag cleanup ordering, or listener-invocation using a divergent event handle. Either way it's a narrow, high-value defect — cancellation not propagating would affect EVERY cancelable-event feature (beforeunload, keydown default prevention, dragdrop, wheel/touch scrolling behavior) — worth checking whether the vanish is drag-specific or global.

**Execution-ready next step**: test cancellation propagation on a NON-drag cancelable event (e.g. synthetic+real keydown preventDefault blocking input, or a wheel listener) — if cancellation vanishes there too, this is a global dispatch defect and arguably the most important open correctness bug in the engine. If drag-specific, trace the DragEvent dispatch path divergence.
