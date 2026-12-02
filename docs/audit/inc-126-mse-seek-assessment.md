# Audit increment 126 — MSE large-leap seek: lane-scale assessment (backlog item 2)

**Date**: 2026-12-03 (windows session). **Status**: ASSESSED — architectural, not lane-scale. Backlog item 2 can close.

## Finding

The backlog item asked: assess lane-scale vs architectural; fix if lane-scale. The assessment already exists with a decisive, evidence-backed verdict in `feather/docs/mse-seek-analysis.md` (Linux lane, 2026-12-01) — this increment confirms it and closes the item.

Key evidence from the analysis:
1. Small forward seeks (<30s) work via microseek-passthrough.
2. Large leaps terminal-fail in BOTH downstream modes: plain-continuation corrupts qtdemux timeline state (post-seek samples stamped pre-seek); the in-band resequence machinery (`SERVO_MSE_INJECT=1`) fires **fully correctly** — flush, stream-start, TIME segment with correct live base — and the failure is identical.
3. When the servo-side logic verifiably does its part correctly and the failure persists, the defect is in qtdemux push-mode adaptation to mid-stream discontinuities — upstream-scale, not servo's logic layer.
4. Prior-round graves document five additional failed mechanism directions (appsrc recreation, bare flushes, re-init discards, stream-reselection deadlock, layer disagreements).

## Verdict

**Architectural.** The correct design is Chrome's chunk-indexed discard+refetch architecture; servo's push-pipeline refeed structurally fights the demuxer. A fix means re-architecting MSE playback around indexed fragments or a demuxer-level intervention upstream in gst — multi-week. Recommend: document as known limitation; no further patch rounds (each heuristic layer accretes on an incorrect foundation).

Windows lane concurs without re-treading: the mechanism evidence is platform-independent (demuxer parse state, not platform rendering), and windows playback shares the same gstreamer push-mode pipeline.
