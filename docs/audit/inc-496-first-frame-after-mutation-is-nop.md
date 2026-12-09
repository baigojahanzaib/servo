# inc-496: First frame after a content mutation builds as visual no-op — one frame of stale content (upstream-scale item)

## Status: DOCUMENTED, UNFIXED — capture-side fixes proven structurally impossible; root cause isolated to webrender tile-cache update timing. User-facing defect class.

## Symptom
After any content mutation (e.g. anchor-positioning visibility flip), the first frame built from the new scene is a visual no-op (`frame.is_nop()` — no off-screen passes, no tile re-rasterization). The correct content only appears in a subsequent frame built from the SAME scene with no intervening display list. In real browsing continuous repaints mask this (one frame of stale content); screenshot capture can freeze exactly the stale window — this is the root cause of the entire mutation-driven capture flake family in css-anchor-position reftests (`position-visibility-anchor-valid-dynamic` ~50-100% flaky depending on machine timing, `change-anchor`, heaviness-correlated batch noise).

## Evidence chain (all validated 2026-12-09, linux lane)
1. Pixel analysis of failing captures: fully pre-mutation content, systematic not torn.
2. Delayed capture (setTimeout 500ms) passes 3/3 — content corrects given time.
3. Frame-level tracing (instrumentation in `/home/ubuntu/wltest/captrace-instrumentation.patch`): the mutation's display list arrives, its frame completes with `repaint_needed=FALSE`; pass/fail is ENTIRELY whether a second bare `generate_frame` completes before capture. Both frames build from the same scene; the nop determination is time/order-dependent.
4. Epoch/readiness/capture-ordering exonerated: servoshell sync paint mode renders synchronously before capture; capture only runs at end of repaint; epoch coherence fixed in #1178/#1180.
5. Layout exonerated: hit-test correct 5/5 in failing configurations; identical display list sequences in pass and fail.

## Eliminated fix paths
- **Capture-side waiting is structurally dead**: a gate requiring a non-nop frame deadlocks 6/6 — in static post-mutation state nothing pumps further frame production; the bare frames in ungated runs are driven by the harness rAF loop which stalls once capture blocks. The capture pipeline has no self-sustaining pump. ANY capture-side waiting strategy shares this fate.
- **Double-frame generation** (chained bare generate_frame after the display list transaction): no effect — back-to-back frame builds both complete before content materializes. Pipeline-order deferral exonerated.
- **FrameRendered notification** (post-rasterize signaling): irrelevant in sync mode — render completes synchronously before capture regardless.

## Webrender architecture facts (verified in webrender-0.70.1)
- Transactions with display lists go through the scene builder thread; scene rebuild on SetDisplayList is unconditional; backend applies built scene BEFORE the frame build; `new_async_scene_ready` sets `frame_is_valid = false`. Ordering is correct-in-design — the first frame build DOES run after scene application.
- `frame.is_nop()` = `passes.is_empty()` = no tiles re-rasterized. The first post-scene frame has NO tile re-rasterization passes despite content change.
- Tile caches carry over between scenes via `prepare_for_new_scene`; invalidation is conditional on per-tile dirty detection.
- `update_tile_caches_for_new_scene` runs synchronously at scene application.

## The precise open question
Two frames built from the same scene: first has zero dirty tiles (nop), second has dirty tiles (correct content). What changes the tile dirty state between the two frame builds with no new scene input? Hypotheses:
1. Tile dirty detection compares display items by identity/content, and the first build's comparison happens against tile state not yet updated for the new scene's primitive list — the comparison itself is what updates it, meaning dirty tiles are detected one build late (off-by-one in the invalidation pipeline).
2. Dependency/invalidation info propagates through the picture cache with a one-frame lag by design (gecko never notices because vsync repaints continuously).
Key files: `webrender/src/tile_cache/mod.rs` (prepare_for_new_scene, per-tile dirty detection), `webrender/src/frame_builder.rs` (build, is_nop), `webrender/src/render_backend.rs` (build_frame ordering, lines ~494-600).

## Why this matters beyond reftests
Any content mutation in any page renders stale content for one frame-build cycle. Heavy scenes (slow tile rasterization) widen the window — matches the observed heaviness-correlation of the batch noise. If servo is ever upstreamed or embedded in products, this is a visible-content-correctness defect.

## Reproduction
```
for i in 1 2 3 4 5 6; do ./mach test-wpt --release --processes 1 \
  tests/wpt/tests/css/css-anchor-position/position-visibility-anchor-valid-dynamic.html \
  2>/dev/null | grep -oE "TEST_END: [A-Z]+" | head -1; done
```
Instrumentation patch: `/home/ubuntu/wltest/captrace-instrumentation.patch` (SERVO_TRACE_CAPTURE=1 frame-level tracing, SERVO_DUMP_SCREENSHOTS=1 png dumps).
