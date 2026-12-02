# Audit increment 216 — idle-CPU spin: root cause and mechanism (linux lane)

## Finding (P0, budget-breaking)

feather-ui burns 100% of one CPU core on ANY idle page — including `about:blank`
with zero JavaScript, zero animation, zero user input. Measured on release
binary: self CPU 100.0-100.3% sustained; zero voluntary context switches per
second (never sleeps). Direct violation of the idle-CPU ~0% budget.

## Evidence chain

1. **perf record** (kernel.perf_event_paranoid=-1): 33.8% kernel syscall
   overhead + 14.0% `__libc_recvmsg` + ~14% in a tight feather-ui code cluster.
2. **strace**: 56,904 recvmsg calls in 3s — ALL EAGAIN (nothing to read);
   14,225 `epoll_pwait(6, [], 1024, 0, NULL, 0) = 0` calls in 3s — timeout
   ZERO, returning zero events. A pure hot-poll, not event-driven work.
3. **Frame instrumentation** (FEATHER_FRAMES=1): no `[frames]` output over 75s
   at full burn — the loop spins without ever painting. Not a repaint loop.
4. Reproduces identically on bare Xvfb — not compositor/environment traffic.

## Root cause

winit's `ControlFlow` is sticky. feather arms `ControlFlow::WaitUntil` in three
places (egui-repaint rearm in RedrawRequested, spin-throttle deferral in the
wake handler, redraw deferral in about_to_wait). When a deadline expires and
the follow-up work completes WITHOUT a redraw happening, nothing ever sets the
control flow back to `Wait` — the expired deadline stays in the past, winit
computes a zero timeout forever, and the event loop hot-polls at full CPU.

The reset logic existed only at the end of the RedrawRequested path — which
never runs when idle, precisely when the reset is needed. The comments in
main.rs documented this failure mode ("an expired WaitUntil leaves the event
loop polling at full speed") but the guard covered only one of the paths.

## Fix (feather shell-new/src/main.rs)

Deterministic control-flow state at the end of every about_to_wait pass:
- spin_pending still waiting → arm a FRESH WaitUntil for the remaining throttle
- no timer outstanding (no deferral, no spin) → explicitly `ControlFlow::Wait`

User events (servo wakes, input, redraw requests) wake the loop regardless of
control flow, so `Wait` is always correct when no timer is outstanding.

## Verification plan

Before/after idle CPU on about:blank and a static HTML page; regression checks
that video playback continuous repaint (has_requested_repaint path), scrolling,
and the deferred-redraw video path still function.

## Notes for other lanes

shell-new/src/main.rs is shared — mac/windows lanes have the same defect if
their event loop follows this code. The 100%-idle burn was invisible in casual
use because it looks like "browser doing browser things"; it only shows under
direct measurement.
