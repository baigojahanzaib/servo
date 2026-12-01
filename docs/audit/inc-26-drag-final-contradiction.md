# Increment 26 — drag dig deepest evidence: the contradiction that localizes the fix

In-dispatch instrumentation result: **162/162 bubbling invoke segments across all dragover dispatches show canceled=false** — preventDefault NEVER lands in any segment of any dragover dispatch, including segments where the zone listener provably runs (page-side counters increment) and provably reads `defaultPrevented=true` inside the listener.

This is a hard logical contradiction under single-object dispatch — which means one of these premises is false, and each is now a checkable one-line verification:
1. the listener's `e` is the same object as the dispatching event (object identity — print both pointers)
2. `set_the_cancelled_flag` actually mutates the same flag bits `DefaultPrevented` reads (trivially true by code reading — but verify no shadowed second flags field on DragEvent subclass)
3. the zone listener runs during THESE dispatches rather than some other nested/re-dispatch (only one dragover firing site exists in the tree — verified by grep)

**Prime suspect after all evidence**: passive-listener handling — if servo treats dragover listeners as passive-by-default (spec says only wheel/touchstart/touchmove are passive-default), `set_the_cancelled_flag` no-ops silently. The defPrev=true readback remains unexplained under this theory, but it's the only mechanism in the tree that selectively suppresses cancellation — VERIFY FIRST: instrument `set_the_cancelled_flag` to log when InPassiveListener blocks a cancel during a dragover. One build cycle, decisive either way.

Repro harness: dndtest2.html on localhost:8899 + xdotool drag (193,238 → 250,363). Working tree devin/drag-drop-fix has all instrumentation. Full evidence chain: inc-22 through inc-26.
