# Increment 172 — correction: longtask is implemented AND empirically verified; inc-170 gap-2 refuted

**inc-170 claimed** `longtask` was a dead type with zero emission sites. That was a grep-coverage error: the search covered `components/script/dom/` but the emission lives in `components/script/event_loop/script_thread.rs`.

## The actual implementation (complete)

- Measurement: `profile_event` times every task; tasks exceeding 50ms are recorded into `pending_longtasks` (script_thread.rs:1934-1944).
- Flush: `handle_msg_from_script` drains pending measurements into `PerformanceEntry` objects via `new_buffered` and queues them on the pipeline's performance object (script_thread.rs:2329-2344).
- `performanceentry.rs:89` even documents this: "for entry types measured by the engine itself (e.g. longtask)".

## Empirical verification (release binary, title-probe harness)

Probe page: 120ms busy-loop in initial script, then `observe({type:"longtask", buffered:true})`:

```
T:obs-ok|hit:longtask:126|post-busy
```

`hit:longtask:126` — the entry fired with duration 126ms for the 120ms loop, correctly capturing the busy task. The trailing `post-busy` marker also confirms the pipeline's event loop was live throughout (focus-managed harness).

Minor spec deviation noted: entries are created with name `"unknown"` rather than the task-attribution name (`"self"` etc. per the Long Tasks API attribution model) — cosmetic; duration/startTime are what RUM scripts consume.

## Revised PerformanceObserver surface verdict (supersedes inc-170 gaps 1-2)

- Core infra: verified correct.
- paint: exonerated (inc-171 — generated+queued end-to-end).
- **longtask: verified working** (this increment).
- Remaining true gaps: layout-shift/event/first-input absent from the enum entirely (each an architectural subsystem of its own); LCP/visibility-state/container emission sites exist but are unverified (need throttle-immune harness).

The web-vitals-relevant surface is substantially healthier than inc-170 reported: of the RUM-critical types, only layout-shift (CLS) is genuinely missing.

## Lesson

Grep-coverage errors are the audit arc's recurring failure mode (third self-correction of this class, after inc-157's cross-contamination and inc-170's throttle contamination). Negative claims now require: grep across the whole crate tree (not subtree) AND emission-path tracing, not just per-directory search.
