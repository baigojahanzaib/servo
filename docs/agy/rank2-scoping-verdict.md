# Rank 2 saturation lever — scoping verdict (sec: Linux lane, post-#234)

## Verdict: measure before architecture — do NOT implement the decoupling blind

## What the code actually shows (verified, this tree)
- Geometry queries (BoxArea/BoxAreas/OffsetParentQuery/ScrollingAreaOrOffsetQuery) require
  ReflowPhases::StackingContextTreeConstruction (layout_impl.rs:~2545).
- BUT the rebuild is gated by need_new_stacking_context_tree (layout_impl.rs:1871) — queries on a
  clean tree cost nothing.
- Scroll updates do NOT dirty the stacking tree: set_scroll_offset_from_script updates scroll
  offsets IN PLACE in the scroll tree (layout_impl.rs:~756). agy's sketch premise ("maintain
  scroll offsets independently") is already half-true in-tree.
- The real amplifier: DOM mutation churn (YouTube mutates constantly) sets RebuildStackingContextTree
  damage; each subsequent geometry query in the 74+/sec storm then rebuilds the FULL single-threaded
  stacking tree + z-sort before answering. Cost is mutation-driven, not scroll-driven.
- The queries genuinely use the tree for transform/clip accumulation (process_box_area_request),
  so decoupling means reimplementing transform accumulation against the fragment tree — a real
  rewrite, multi-day, high regression risk for marginal certainty of win.

## Correct first step: instrument, don't rewrite
The SERVO_SCRIPTPROF/FEATHER counters exist. Before any multi-day rewrite:
1. Add a counter around build_stacking_context_tree (count + cumulative ms per 10s window).
2. Measure on the YouTube scroll-wave rig: if stacking-tree rebuilds are <20% of layout time,
   Rank 2 is dead as a lever and the remaining saturation cost lives elsewhere (restyle/box-tree/
   display-list). If >50%, the rewrite is justified and the measurement becomes the before/after
   instrument.
3. Cheap hygiene regardless: cache the env-var lookups in OnceLock (layout_impl.rs:765,1262) — trivial.

## Estimated cost if justified: 3-5 days, high regression risk on transformed/positioned content.

## MEASUREMENT VERDICT (2026-11-30, telemetry landed as #236)

YouTube search scroll-wave rig, debug build, SERVO_SCRIPTPROF:
- stacking-tree rebuilds during active scroll saturation: 9-26 rebuilds per 10s window,
  avg cost growing 4.5ms -> 26.7ms as DOM deepens; worst window 293ms/10s.
- denominator from scriptprof breakdown: rendering-update(layout) = ~90% of the script
  thread's 4s windows during saturation (~3.6s per 4s window).
- rebuild fraction of layout cost: ~100ms per 4s window / 3600ms = ~3%.

VERDICT: rank-2 geometry-query decoupling is DEAD as a saturation lever. Eliminating the
ENTIRE stacking-tree rebuild cost saves ~3% of the layout time that dominates saturation.
The 90% lives in restyle/box-tree/fragment-tree/display-list work itself. Do NOT do the
multi-day rewrite. agy's ranked-list premise falsified by measurement — exactly what the
measure-first step was for.
