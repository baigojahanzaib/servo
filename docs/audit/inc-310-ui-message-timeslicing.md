# inc-310: UI-thread embedder message time-slicing

## Mechanism

`Servo::spin_event_loop` is called on Feather's UI thread. Before this
increment it drained the embedder/network/constellation selector until all
currently reachable messages were handled. Page loads can produce bursts of
network and constellation messages; even when individual handlers are short,
an unbounded burst can monopolize the UI thread for long enough to delay input,
repaint, and present. This is a mechanism-level candidate for the
real-hardware UI-event-pump stalls.

Steady-state evidence pointed away from continuous script saturation. On a
30s YouTube homepage run, `SERVO_SCRIPTPROF=1` showed the first 4s window at
26% idle / 39% messages / 34% rendering, but subsequent windows were 96–100%
idle with 0% message processing. Thus after startup the script thread is not
continuously saturated, while the UI thread can still be monopolized by the
embedder message drain.

## Change

`components/servo/servo.rs` now budgets embedder/network/constellation message
handling at 4ms per `spin_event_loop` turn. If the budget is exhausted, the
remaining messages stay queued and Servo explicitly wakes the embedder event
loop so the backlog continues on the next UI turn instead of being stranded
without a new send-side wake.

This does not preempt a single expensive message handler; it prevents many
small and medium handlers from compounding into one unbounded UI-thread stall.

## Validation

- `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --lib` passes.
- Local evidence for the premise: `/home/ubuntu/wltest/inc309-scriptprof2.log`.
- Hardware validation still required with the automatic `ui_stall` telemetry
  merged in Feather #823: compare `spin_event_loop` stall count/duration on
  YouTube homepage and watch-page use.

## Scope and risks

This is a scheduling/fairness fix, not a site-specific workaround. It can
defer low-priority asynchronous embedder work by one or more UI turns under a
burst, but preserves ordering within each channel and explicitly re-wakes so
queued work is not lost. Paint-thread message handling is still unbounded and
remains a separate attribution question if `spin_event_loop` stalls persist.
