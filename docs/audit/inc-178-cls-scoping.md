# Increment 178 — layout-shift (CLS) scoping: architectural, recommend defer

## What exists

Nothing. Zero hits for layout-shift/LayoutShift across the crate tree — no enum entry, no webidl, no attribution types, no layout hooks. The `PerformanceObserver` plumbing it would ride on is verified healthy (inc-170/172/173/174), so the feature is purely additive infrastructure — but it is infrastructure across three layers.

## What the spec requires (sketch of implementation surface)

1. **Shift detection in layout**: after each layout pass, compare the previous frame's visual representation with the new one — for every visible node, determine whether its start point moved. Requires retaining per-node geometry across frames and diffing — layout currently doesn't keep a stable cross-frame node-geometry mapping (fragment trees are rebuilt; nodes would need stable identity keys — OpaqueNode exists and could serve).
2. **Impact + distance fraction computation**: union of affected regions (old+new visual rects of shifted nodes plus the viewport area they affect), normalized by viewport area; max displacement normalized by viewport dimension. Geometric computation in layout/paint.
3. **Input-exclusion window**: shifts within 500ms of user input are excluded — needs `had_recent_input` tracking in the document event handler (does not exist).
4. **Session windowing**: CLS is reported in session windows (shifts clustered with <1s gaps, capped at 5s windows) — the entries report per-window aggregated scores, not raw shifts.
5. **The entry types**: `LayoutShift` + `LayoutShiftAttribution` webidl + enum entries + the `layout-shift` EntryType variant.

## Size estimate

Multi-week in a mature engine; in servo possibly 1-2 weeks of focused work — the geometry-retention problem (1) is the hard core: diffing fragment trees across frames with stable node identity is an invasive layout change with real perf cost risk (memory for retained geometry, compute for diffing every frame). This is firmly architectural, not lane-scale.

## Recommendation: DEFER — lowest-value-per-cost item on the perf surface

Unlike paint/LCP/longtask (free or nearly-free — the machinery existed), CLS must be built from zero, and its value is **observability-only**: no site breaks or behaves differently for lack of CLS reporting. It matters for RUM fidelity comparison against Chrome, not for user experience. The remaining gap is documented here for whoever prioritizes web-vitals completeness; the cost-benefit says every other remaining item in the backlog outranks it.

If ever implemented: start with step 3+4 as trivial standalone pieces, and gate the geometry diffing behind a pref from day one — the frame-diff cost is exactly the kind of thing that should be measurable independently.
