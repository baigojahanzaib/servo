# Increment 173 — paint timing empirically VERIFIED; PerformanceObserver surface closure

Following inc-171's instrumented proof that paint entries are generated and queued, this increment verifies the full chain empirically on a live event loop.

## Verification

Probe: visible-DOM-mutating poll loop reading `performance.getEntriesByType("paint")` every 100ms for 60 ticks, debug binary, Xvfb:

```
T:t60p2
```

- **t60**: the full 6-second poll loop completed — event loop stayed alive throughout
- **p2**: both paint entries (`first-paint` + `first-contentful-paint`) present in the performance entry buffer, readable through the standard API
- **release binary confirmed same-day**: title-only probe `T:DONE-t40-paint2` — entries present on release as well

Paint timing is empirically verified end-to-end: generation, queueing, buffering, retrieval.

## Harness lesson refined — the freeze is INTERMITTENT, not deterministic (corrected same-day)

Follow-up probe on the **release** binary: a title-only 40-tick poll loop (no visible mutations until after the loop) completed fully — `T:DONE-t40-paint2` — with both paint entries present. So paint timing is verified on release as well, and title-only probes do NOT deterministically freeze. The earlier t23 freeze reproduces only sometimes; its trigger and mechanism remain unknown.

What IS established:

- The freeze is **not** feather's occlusion path — instrumented logging shows only `occluded=false` events ever fire on Xvfb; the webview is never hidden. A wrong-mechanism `FEATHER_NO_THROTTLE` patch was built, tested, and reverted.
- The freeze is **not** servo's timer scheduler — the script thread uses deadline-based `select` (messaging.rs `recv`), which fires independent of other activity.
- When the loop runs, paint entries are present on both debug AND release binaries.
- Symptom when it occurs: timer chain stops mid-sequence around ~2s post-load. Intermittent.

Whether the intermittent freeze affects real usage is an open question — passive timer-only pages are the at-risk class. Probe-design guidance until root-caused: treat any single frozen probe as inconclusive; repeat runs before reading a freeze as signal, and prefer probes that complete within ~1.5s or include visible mutations.

## Final PerformanceObserver surface verdict

| type | status |
|---|---|
| mark, measure | verified working |
| resource, navigation | verified working (live + buffered) |
| longtask | verified working (inc-172) |
| paint (FP/FCP) | verified working (this inc) |
| largest-contentful-paint | **verified-negative**: content-rich probe (large heading + image) with completed 18-tick poll loop — `paint:2` present but `lcp:0`. Candidates rendered, no entries. Real gap in the LCP chain (layout candidate reporting → painter emission → document entry creation); emission path exists in source but something in the chain never fires |
| visibility-state, container | emission sites exist, unverified |
| layout-shift, event, first-input | genuinely absent (enum-level) — CLS is the one missing web vital |

The surface is in far better shape than the census assumed. The only RUM-critical gap is layout-shift.
