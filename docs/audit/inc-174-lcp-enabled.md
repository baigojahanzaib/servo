# Increment 174 — LCP root-caused to a default-off pref; enabled and verified

## Dig trail

1. inc-173 verified LCP negative: content-rich probe `lcp:0` while `paint:2` fired in the same probe — candidates rendering, no entries.
2. Source audit showed the full chain plumbed: layout candidate computation → display-list handoff → painter epoch-gated emission → post-reflow candidate registration on the document → entry creation.
3. Instrumented diagnosis (eprintln at layout/window/document points): `mark_paint_timing` ran 22 times with `imgs=0 texts=0` — the accumulation vectors were ALWAYS empty.
4. Root cause: `collect_image_record`/`accumulate_text_rect` early-return unless `largest_contentful_paint_enabled` — a servo pref **defaulting to false** (components/config/prefs.rs). The entire LCP subsystem was implemented but compiled-inert.

## Fix

servo#570: one-line pref flip. Verified live: same probe `T:n11-lcp2-paint2` — two progressive LCP candidates (heading then image) alongside the paint:2 control.

`container_timing_enabled` also defaults off — left off deliberately: WICG draft spec, unlike LCP which is a standard core web vital. Documented here as a known deliberate divergence; note `container` remains advertised in `supportedEntryTypes` while inert — same spec-lie pattern as longtask was accused of (falsely). If left off, consider filtering it from the advertised list.

## PerformanceObserver surface — FINAL verdict (supersedes all prior)

| type | status |
|---|---|
| mark, measure, resource, navigation | verified working |
| longtask | verified working (inc-172) |
| paint (FP/FCP) | verified working debug+release (inc-173) |
| largest-contentful-paint | **verified working** post-flip (this inc) |
| visibility-state | emission site exists (document.rs:5910, fires on visibility change); `vs:0` in probes is CORRECT for never-hidden pages — effectively verified-by-design |
| container | inert behind deliberate-off pref (WICG draft) |
| layout-shift, event, first-input | genuinely absent — CLS the one missing web vital |

The RUM surface is now effectively complete except CLS. Every analytics/perf script on the web that reads paint/LCP/longtask/resource/navigation timings now gets real data.

## Meta-lesson for the audit arc

A feature can be fully implemented and still user-invisible behind a default-off pref. Negative verifications must check for pref gates as part of emission-path tracing — `grep "pref!"` in the feature's code path is now part of the negative-claim checklist alongside whole-crate grep coverage (inc-172 lesson) and throttle contamination (inc-171 lesson).
