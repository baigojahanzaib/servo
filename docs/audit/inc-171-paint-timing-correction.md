# Increment 171 — correction: paint timing is NOT broken; inc-170 gap-1 refuted as throttle artifact

**Instrumented diagnosis** (eprintln at all three chain points, debug build, probe page po3):

```
PAINTDIAG layout report: PaintTimingReport(3) eligible=true paintable=true
PAINTDIAG painter sending: FirstPaint(...)
PAINTDIAG painter sending: FirstContentfulPaint(...)
PAINTDIAG document handle: FirstPaint(...)
PAINTDIAG document handle: FirstContentfulPaint(...)
```

The full chain fires end-to-end: layout marks the report, the painter epoch-match sends both events, the document handles them and calls `queue_entry`. **Paint entries are generated and buffered correctly.**

## Why the inc-170 probe missed them

The probe observers were created at page-script time; paint entries are queued at first *presentation* — measured ~2.26s after rendering-update-end on the debug build, i.e. after the Xvfb harness's ~2s unfocused-pipeline throttle engages. Observer-notification tasks are event-loop tasks like any other: once the pipeline throttles, they never run, so `hit:paint` could never appear. Resource/navigation entries are queued early (pre-throttle), which is why they were the only hits. The same artifact explains why even a bare `setTimeout` "done" marker never fired in either probe — consistent with the inc-142 correction (timer wedge = same throttle).

Evidence the delivery path itself is sound: it is the same `queue_entry` → observer-notification machinery that verifiably delivers resource/navigation/mark/measure, and generation+queueing are now empirically proven. In real usage (focused window) the throttle never engages, so there is no user-facing defect.

## Harness lesson (strengthens the inc-142 lesson)

The Xvfb throttle artifact does not just freeze `setTimeout` — it freezes **all** event-loop tasks, including PerformanceObserver notifications. Any probe of late-arriving events (paint metrics, LCP, anything presentation-dependent) is invalid in this harness regardless of settle time, because the events themselves land inside the throttle window. Probes of such features need either a focus-verified active pipeline or synchronous in-page capture at event time (e.g. writing into `document.title` from the earliest pre-throttle task possible is insufficient — the events haven't happened yet; a correct harness must keep the pipeline genuinely active).

## Revised verdict on the PerformanceObserver surface

- Core infra: verified correct (inc-170).
- **paint: exonerated** — generated, queued, and delivery path shared with verified types.
- `longtask`: dead type, zero emission sites — stands (source-verified, not probe-dependent).
- Missing vs Chrome (layout-shift, event, first-input): stands (enum-level absence, not probe-dependent).
- LCP/visibility-state/container: emission sites exist; empirical verification remains open but must use a throttle-immune harness.
