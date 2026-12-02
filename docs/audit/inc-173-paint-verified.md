# Increment 173 — paint timing empirically VERIFIED; PerformanceObserver surface closure

Following inc-171's instrumented proof that paint entries are generated and queued, this increment verifies the full chain empirically on a live event loop.

## Verification

Probe: visible-DOM-mutating poll loop reading `performance.getEntriesByType("paint")` every 100ms for 60 ticks, debug binary, Xvfb:

```
T:t60p2
```

- **t60**: the full 6-second poll loop completed — event loop stayed alive throughout
- **p2**: both paint entries (`first-paint` + `first-contentful-paint`) present in the performance entry buffer, readable through the standard API

Paint timing is empirically verified end-to-end: generation, queueing, buffering, retrieval.

## Harness lesson refined (supersedes part of inc-171's lesson)

Earlier probes froze at ~2.3s (t23 of a 100ms poll loop) — but ONLY when the probe mutated nothing visible. A probe that writes textContent every tick runs to completion. The freeze is real in the harness and its mechanism is still unknown (candidates: servo event-loop sleep when no rendering activity occurs; timer scheduling interaction), but it is **not** feather's occlusion path — instrumented occlusion logging shows only `occluded=false` events ever fire on Xvfb, and the webview is never hidden. A wrong-mechanism `FEATHER_NO_THROTTLE` patch was built, tested, and reverted for this reason.

Probe-design rule going forward: **probes must mutate visible DOM content in their measurement loops** — title-only mutations freeze. This also explains why heavy-app sweeps (continuous activity) were never affected while static probe pages were.

Whether the freeze affects real usage is an open question: real pages with passive timer-only activity (e.g. a page polling an API every 30s with no visual change) might hit the same freeze. That is now the top open correctness question in this area — entry point: why does the event loop stop processing timer tasks in the absence of rendering activity, given script threads run on their own threads.

## Final PerformanceObserver surface verdict

| type | status |
|---|---|
| mark, measure | verified working |
| resource, navigation | verified working (live + buffered) |
| longtask | verified working (inc-172) |
| paint (FP/FCP) | verified working (this inc) |
| largest-contentful-paint | emission path exists; empirical verification blocked on probe design (LCP needs real contentful paints — next probe iteration) |
| visibility-state, container | emission sites exist, unverified |
| layout-shift, event, first-input | genuinely absent (enum-level) — CLS is the one missing web vital |

The surface is in far better shape than the census assumed. The only RUM-critical gap is layout-shift.
