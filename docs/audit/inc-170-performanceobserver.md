# Increment 170 — PerformanceObserver verified: core infra correct, three gaps

**Method**: empirical probes on the release binary (title-probe channel, Xvfb :99, focus-managed), plus source audit of emission sites.

## Verified working

- `PerformanceObserver` constructor, `observe({entryTypes})` and `observe({type, buffered})` — no exceptions.
- Callback delivery works: entries fired live for `measure`, `mark`, `resource`, `navigation` in the live-observe probe.
- Buffered replay works: `type+buffered:true` probe hit `resource` and `navigation` — the performance entry buffer (`performance.rs` `queue_entry` → `buffer.entries`) is correctly implemented per spec.
- `supportedEntryTypes` reports 9 types: container, largest-contentful-paint, longtask, mark, measure, navigation, paint, resource, visibility-state.

## Gaps found

1. **`paint` entries never reach observers in practice**. Emission path exists (`document.rs handle_paint_metric` queues `PerformancePaintTiming` for FirstPaint/FirstContentfulPaint), but a buffered probe on a trivial painted page never hit `paint` — while `resource`/`navigation` hit on the same page in the same run. Either `PaintMetricEvent` never fires in this configuration (compositor feedback path?) or emission is conditional on something the probe page doesn't trigger. Follow-up: instrument whether `handle_paint_metric` is ever invoked; if not, trace where PaintMetricEvent should originate. Impact: **high** — first-contentful-paint is the metric every analytics/perf script on the web reads; its absence is silent (observers just never fire), and RUM libraries conclude nothing rather than erroring.

2. **`longtask` is a dead type — zero emission sites**. Advertised in `supportedEntryTypes` but nothing in the tree constructs a longtask entry. Any observer of it is silently empty forever. Either implement (needs a task-duration hook in the event loop) or remove from the advertised list — advertising it is worse than omitting it, since scripts infer capability from the list.

3. **Missing types vs Chrome**: `layout-shift`, `event`, `first-input` are absent from the `EntryType` enum entirely. Layout-shift (CLS) is the second core web vital after LCP; event/first-input cover interaction latency. These are separate spec subsystems (layout-shift needs layout participation; event timing needs input pipeline hooks) — each is its own increment, documented here as the frontier.

4. **Unverified-but-plumbed**: `largest-contentful-paint` (emission exists at document.rs:4320), `visibility-state` (document.rs:5910), `container` timing — emission sites exist; not empirically confirmed firing. The probe page's trivial content may not produce LCP candidates; a content-rich probe is the follow-up.

## Probes

- Live observe all types: fired measure/mark/resource/navigation; silent for paint/container/lcp/longtask/visibility-state.
- Buffered per-type observe: hit resource+navigation only.

## Verdict

Core PerformanceObserver infrastructure is spec-correct and functional. The user-visible gap is concentrated in **paint timing** (emission path exists but never fires — root-causeable, lane-scale dig) and the **absent web-vitals types** (layout-shift, event, first-input — each architectural-ish). `longtask` should be removed from `supportedEntryTypes` or implemented; as-is it's a spec lie.
