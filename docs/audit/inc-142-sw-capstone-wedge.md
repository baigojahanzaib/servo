# Audit increment 142 — offline capstone: registration resolves, then the event loop wedges (Linux)

**Date**: 2026-12-02
**Method**: capstone probe for the offline-readiness arc — a page that
registers a service worker which caches a shell asset during install and
serves it from cache. Defensive step-reporting probe, title-channel
extraction, two origins compared.

## Result — a real defect surfaced

Fresh origin (`localhost:8988`, no prior SW):
```
T:load|registered
```

Origin with a prior SW registration (`localhost:8977`, inc-140's `sw.js`):
```
T:load
```

Decoded:

1. `register()` **resolves** on a fresh origin — consistent with inc-140.
2. **Nothing after registration fires**: neither the `ready` promise nor —
   critically — a bare `setTimeout(8000)` scheduled OUTSIDE the promise
   chain. Timers freezing is not explained by SW lifecycle semantics; it
   indicates the event loop wedges after registration completes.
3. On the origin with a pre-existing registration, even `register()`'s
   resolution doesn't arrive — second-registration/update flow is
   additionally implicated.
4. inc-140's probe DID get promise resolution + interception in the same
   session — so the wedge is conditional/timing-dependent, not a hard
   always-fail. inc-140's probe also did NOT verify that timers kept
   firing after registration; the wedge may have been present then too,
   masked by the probe completing before it mattered.

## Impact assessment

This is the difference between "interception works in a probe" and
"offline apps work": any real app registers the SW and then keeps using
timers/XHR for its normal operation. If post-registration timer wedging
is general, it breaks every real offline app even though the mechanism
probes pass. **The capstone test caught what the mechanism probes
structurally could not** — arguing for end-to-end verification as the
closure standard for platform features.

## Dig entry points (not yet root-caused)

- Whether the wedge correlates with `skipWaiting`/`clients.claim` in the
  SW, or happens with a no-op SW too (bisect the SW script).
- Whether timers freeze or the whole task loop stops (probe with a
  rAF loop + a sync title write in a timer that re-schedules itself).
- Whether the wedge is in the SW thread blocking the content thread
  (registration IPC deadlock) vs. timer-source starvation.
- Repro harness: `/tmp/swtest/offline.html` + `offlinesw.js` on the Linux
  lane VM; fresh-origin vs prior-registration comparison is the key
  discriminator.

## Arc status

Offline-readiness arc: SW fetch interception verified (inc-140), cache
storage verified + `keys()` implemented (inc-141, PR #523), but the
capstone blocks the "offline apps work" verdict until the post-registration
wedge is root-caused. Honest master-table status: **SW core verified,
integration wedge open**.


## CORRECTION (same-day, same session)

The timer-freeze half of this wedge is **refuted as a harness artifact**:
follow-up probes showed `setTimeout` stopping ~2s after load on a plain
page with NO service worker at all. Servo throttles pipelines whose window
lacks focus/visibility (`set_throttled` → `slow_down_timers`); on the
WM-less Xvfb harness the window never gains proper focus, so timers die.
Raising+focusing the window (xdotool windowraise/windowfocus) releases the
throttle — delayed timers all fired immediately.

What survives the correction: after registration resolves, the SW chain
(`ready` resolution → activation completion) still does not advance even
with the window focused — the lifecycle-timing questions from inc-140
(stale `state`, `claim()` not setting controller) remain the open dig,
but there is no evidence of a general event-loop wedge. Downgrading the
master-table status from "integration wedge open" to **lifecycle-timing
dig open, harness-artifact lesson banked**.
