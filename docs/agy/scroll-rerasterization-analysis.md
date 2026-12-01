# Feather-Engine (Servo Fork) Scroll Blank-Region Analysis

## 1. Exact Trace: Scroll Event -> Offset Update -> Display List / Scroll Node -> WebRender Frame -> Rasterization

Scrolling in this fork has **two decoupled paths**: an immediate **APZ (Paint-side) scroll path** that scrolls the *existing* WebRender display list, and an asynchronous **Script/Layout round-trip** that is **mandatory** for newly exposed below-fold content whenever **Lever C viewport-margin display-list culling** (`#124` / `#181`) has omitted off-screen fragments.

### Path A: Immediate Paint-Side Scroll & WebRender Frame (APZ)
1. **Input event arrival & fast-path scroll enqueueing**:
   - Wheel input enters `WebViewRenderer::notify_input_event` (`components/paint/webview_renderer.rs:519-590`).
   - If `can_fast_path` is true (no non-passive wheel listeners, `webview_renderer.rs:560-564`), it calls `notify_scroll_event` (`webview_renderer.rs:569, 879-882`) -> `on_scroll_window_event` (`webview_renderer.rs:884-896`), pushing `ScrollZoomEvent::Scroll` onto `pending_scroll_zoom_events`. Otherwise it buffers in `pending_wheel_events` until `notify_input_event_handled` (`webview_renderer.rs:1297-1304`) confirms `!DefaultPrevented`.
   - Touch pan/fling pushes to `pending_scroll_zoom_events` at `webview_renderer.rs:411, 678, 823`.
2. **Scroll offset update in Paint's `ScrollTree`**:
   - On each update tick, `Paint::perform_updates` (`components/paint/paint.rs:847-861`) calls `Painter::perform_updates` (`components/paint/painter.rs:500-527`).
   - `WebViewRenderer::process_pending_scroll_and_pinch_zoom_events` (`webview_renderer.rs:904-996`) coalesces pending scroll deltas and calls `scroll_node_at_device_point` (`webview_renderer.rs:1002-1059`).
   - `scroll_node_at_device_point` hit-tests WebRender (`webview_renderer.rs:1024`) and mutates `pipeline_details.scroll_tree.scroll_node_or_ancestor(...)` (`webview_renderer.rs:1035`, implemented in `components/shared/paint/display_list.rs:594-606, 262-330`).
   - If scrolling occurred, `webview_renderer.rs:976-980` calls `send_scroll_positions_to_layout_for_pipeline` (`webview_renderer.rs:276-304`), sending `EmbedderToConstellationMessage::SetScrollStates` to the Constellation.
3. **WebRender transaction & frame generation**:
   - Back in `Painter::perform_updates` (`painter.rs:523-526`), `maybe_send_scroll_and_dynamic_property_updates_transaction` (`painter.rs:1335-1364`) creates a `webrender_api::Transaction`, calls `transaction.set_scroll_offsets(update.external_scroll_id, vec![SampledScrollOffset { offset: update.offset, generation: 0 }])` (`painter.rs:1349-1357`), calls `self.generate_frame(&mut transaction, RenderReasons::ANIMATED_PROPERTY | RenderReasons::APZ)` (`painter.rs:1359-1362`, which calls `transaction.generate_frame(0, true, false, reason)` at `painter.rs:1156-1159`), and dispatches via `webrender_api.send_transaction(self.webrender_document, transaction)` (`painter.rs:1188-1191`).
   - Programmatic scrolls from script take `PaintMessage::ScrollNodeByDelta` (`paint.rs:487-501`) -> `Painter::scroll_node_by_delta` (`painter.rs:1511-1552`), which similarly sends `transaction.set_scroll_offsets` + `generate_frame(RenderReasons::APZ)`.
4. **Rasterization scheduling**:
   - WebRender builds the frame on its RenderBackend/WRWorker threads and invokes `RenderNotifier::new_frame_ready` (`components/paint/render_notifier.rs:34-52`), sending `PaintMessage::NewWebRenderFrameReady`.
   - `Paint::handle_messages` (`paint.rs:818-843`) calls `Painter::handle_new_webrender_frame_ready` (`painter.rs:2232-2267`), which sets `RepaintReason::NewWebRenderFrame` (`painter.rs:2238`).
   - When the embedder calls `Paint::render` (`paint.rs:801-804`) -> `Painter::render` (`painter.rs:627-699`), rasterization executes either:
     - On the dedicated `PaintThread` (`paint_thread.rs:447-537`, `renderer.update()` + `renderer.render(size, buffer_age)` at `paint_thread.rs:464-468` sync or `507-511` async via `Painter::render_on_paint_thread_async` at `painter.rs:738-816`), or
     - Inline on the embedder thread (`painter.rs:660-670`, `renderer.update()` + `renderer.render(size, 0)`).

### Path B: Newly-Exposed Content Rasterization (Lever C Display-List Rebuild Round-Trip)
**Critical architectural fact in this fork**: `DisplayListBuilder::build` (`components/layout/display_list/mod.rs:290-371`) implements **Lever C viewport-margin culling** (`#124`, extended to nested scroll containers in `#181`):
- `root_cull_rect` covers `[scroll_offset - margin, scroll_offset + viewport + margin]` with `margin_x = max(viewport.w, 800.0)` and `margin_y = max(viewport.h * 2.0, 1600.0)` (`display_list/mod.rs:301-312`), propagated into descendant `SpatialTreeNodeInfo::Scroll` nodes (`display_list/mod.rs:316-338`).
- During `PaintTraversal`, `is_box_culled` (`components/layout/display_list/paint_traversal.rs:60-89`, invoked at lines `305` and `430`) **completely omits** any non-stacking-context `BoxFragment` outside `cull_rect` from the WebRender display list and records `culled_nodes[state.spatial_id.index] = true`.
- **Therefore, WebRender's APZ scroll (Path A) CANNOT rasterize content beyond `viewport_h + margin_y` (`~2400px`) because those primitives do not exist in WebRender's display list.**
- New-content rasterization is only scheduled after a full cross-thread round-trip:
  1. `Constellation` forwards `SetScrollStates` (`components/constellation/constellation.rs:1470, 6913`) as `ScriptThreadMessage::SetScrollStates`.
  2. `ScriptThread::handle_msgs` queues it in `self.deferred_messages` (`components/script/event_loop/script_thread.rs:1462` — NOT `priority_input` at line `1458`).
  3. `ScriptThread::handle_set_scroll_states` (`script_thread.rs:2161-2181`) calls `window.layout_mut().set_scroll_offsets_from_renderer(&scroll_states.offsets)` (`components/layout/layout_impl.rs:796-811`) and `handle_embedder_scroll_event` (`components/script/dom/document/document_event_handler.rs:2296-2318`).
  4. `LayoutThread::set_scroll_offsets_from_renderer` updates `stacking_context_tree.paint_info.scroll_tree` and calls `maybe_invalidate_culled_display_list_for_scroll` (`layout_impl.rs:2000-2022`). If any culled scroll node's cumulative scroll offset moved by `>= thresh` (`margin * 0.5`), it clears `*culled = None` and sets `self.need_new_display_list.set(true)` (`layout_impl.rs:2019-2020`).
  5. At the end of the turn, `maybe_schedule_rendering_opportunity_after_ipc_message` (`script_thread.rs:1308-1371, 1587`) checks `document.needs_rendering_update` (`components/script/dom/document/document.rs:3687-3746`, checking `layout().needs_new_display_list()` at line `3702`) and schedules a `16.667ms` timer (`script_thread.rs:1355, 1370`).
  6. When the timer fires, `ScriptThread::update_the_rendering` (`script_thread.rs:1121-1300`) calls `Document::update_the_rendering` (`document.rs:3765-3821`) -> `Window::reflow(ReflowGoal::UpdateTheRendering)` (`components/script/dom/window/window.rs:2817-3027`) -> `LayoutThread::build_display_list` (`layout_impl.rs:1897-1998`).
  7. `LayoutThread::build_display_list` rebuilds the display list centered on the new `scroll_offset` and sends `PaintMessage::SendDisplayList` (`layout_impl.rs:1981-1985`).
  8. Because `ReflowPhasesRun::BuiltDisplayList.needs_frame()` is `true` (`components/shared/layout/lib.rs:724-728`), `ScriptThread::update_the_rendering` sends `PaintMessage::GenerateFrame` (`script_thread.rs:1282-1294`).
  9. `Painter::handle_new_display_list` (`painter.rs:1600-1692`) calls `transaction.set_display_list(epoch, ...)` + `update_transaction_with_all_scroll_offsets` (`painter.rs:1688-1691`, **no `generate_frame` here**).
  10. `Painter::generate_frame_for_script` (`painter.rs:1694-1703`) checks `self.frame_delayer.needs_new_frame()` (`painter.rs:1697`) and, if unblocked, sends `generate_frame(RenderReasons::SCENE)`.

---

## 2. Top 3 Ranked Hypotheses for Newly-Exposed Content Never Rasterizing on Complex Pages (YouTube)

### Rank 1: Lever C Viewport-Margin Display-List Culling (`#124`/`#181`) + Broken/Stalled Rebuild Round-Trip
- **Mechanism & Citations**:
  - `components/layout/display_list/mod.rs:292-370`, `components/layout/display_list/paint_traversal.rs:60-89, 305, 430`, `components/layout/layout_impl.rs:1942-1954, 2000-2022`.
  - Below-fold boxes beyond `scroll_y + viewport_h + max(2*viewport_h, 1600px)` are omitted from the WebRender display list. Meanwhile, YouTube's fixed sidebar chrome (`position: fixed`) attaches to `root_reference_frame_id` (`index 0`, where `cull_rects[0] == None`), so it is **never culled** — directly explaining *"entire below-fold region blank while sidebar chrome text renders"*.
  - Simple pages either fit within the cull window (`culled_origins == None`) or have an idle `ScriptThread` that immediately completes the rebuild round-trip.
  - On complex pages (YouTube), the rebuild round-trip has multiple concrete failure/stall points:
    1. **One-shot invalidation clearance**: `maybe_invalidate_culled_display_list_for_scroll` (`layout_impl.rs:2018-2021`) sets `*culled = None` as soon as `exceeded` is true; if a subsequent `reflow` is skipped/render-blocked (`script_thread.rs:1273`, `window.rs:2846`) or `need_new_display_list` is cleared by an empty/intermediate pass, further scrolling never re-triggers invalidation.
    2. **Nested/overflow cull-rect mismatch (`#181`/`#182`)**: `display_list/mod.rs:316-338` propagates `cull_rects` into descendant `Scroll` nodes via `parent_cull_rect.translate(info.offset)`, and `#182` (`stacking_context.rs:1177-1190`) skips `ScrollTreeNode` creation for non-overflowing `overflow: hidden` boxes, causing descendants to be tested against ancestor `cull_rects` using `border_rect().union(&scrollable_overflow())` (`paint_traversal.rs:75-78`) — where `scrollable_overflow_for_parent()` (`box_fragment.rs:662`) excludes overflow of any `establishes_scroll_container` child, which can cull a container whose children extend into the viewport.
    3. **`ScriptThread` starvation & `FrameDelayer` gating**: `SetScrollStates` is queued in `deferred_messages` (`script_thread.rs:1462`, 6ms slice budget at `1494`) behind heavy YouTube JS/timers, and `generate_frame_for_script()` (`painter.rs:1694-1703`) drops `RenderReasons::SCENE` frames if `frame_delayer.pending_canvas_images` (`painter.rs:2307, 2352-2354`) has any stuck `<canvas>` epoch.
- **One-line confirmation experiment**: Change `if highlighted_dom_node.is_none() &&` to `if false &&` at `components/layout/display_list/mod.rs:292` (disabling Lever C culling) and deep-scroll YouTube search results — if below-fold content immediately renders, Lever C culling/invalidation is confirmed as the root cause.

### Rank 2: `PaintThread` Swap-Chain Partial-Present (`SwapChainPartialPresent` + `buffer_age`, Lever D `#126`) Damage-Rect Desync
- **Mechanism & Citations**:
  - `components/paint/paint_thread.rs:413-417, 442-443, 458-478, 501-521, 579-583`.
  - Whenever `PaintThread` is active (default for surfman-backed GPU contexts, `painter.rs:267-301`), it configures WebRender with `CompositorConfig::Draw { max_partial_present_rects: 1, draw_previous_partial_present_regions: true, partial_present: Some(Box::new(SwapChainPartialPresent)) }` and passes computed `buffer_age` to `renderer.render(size, buffer_age)` while skipping `clear_background` when `buffer_age != 0`.
  - On complex pages with multiple WebRender picture-cache slices (fixed sidebar + scrolling feed + `PREFER_COMPOSITOR_SURFACE` video at `display_list/mod.rs:1084`), if WebRender's `buffer_damage_tracker` computes an incorrect/empty dirty rect for a recycled swap-chain surface (or a newly allocated/cleared surface reuses an ID with stale `surface_last_frame`), newly exposed tiles outside the single partial-present rect are never blitted into the swap-chain buffer.
- **One-line confirmation experiment**: Remove `compositor_config` at `components/paint/paint_thread.rs:413-417` and force `buffer_age = 0` at `paint_thread.rs:468, 511`, then re-test deep-scroll on YouTube.

### Rank 3: `FrameDelayer` Canvas-Epoch Stall (`SendDisplayList` Without `GenerateFrame`) & `FEATHER_IMGMEM` Eviction
- **Mechanism & Citations**:
  - `Painter::handle_new_display_list` (`components/paint/painter.rs:1688-1691`) sends `transaction.set_display_list(...)` **without** `generate_frame()`, relying on `Painter::generate_frame_for_script` (`painter.rs:1694-1703`). If any `<canvas>` in the pipeline added an entry to `FrameDelayer::pending_canvas_images` (`painter.rs:2331-2350`) whose `ImageUpdate::UpdateImage(_, _, _, Some(epoch))` never arrives, `frame_delayer.needs_new_frame()` (`painter.rs:2352-2354`) stays `false` forever, suppressing `RenderReasons::SCENE` frames (while APZ scroll frames still fire against stale/culled scenes).
  - Additionally, `FEATHER_IMGMEM` is **default-ON** (`components/pixels/lib.rs:416-420`) and evicts decoded image bytes beyond `2 * viewport_h` (`components/layout/layout_impl.rs:812-856`), relying on `SetScrollStates` -> `reupload_evicted_images` to restore thumbnails (explaining blank thumbnails, though not blank text by itself).
- **One-line confirmation experiment**: Run with `FEATHER_IMGMEM=0` and add `eprintln!("frame_delayer blocked: {:?}", self.frame_delayer.pending_canvas_images);` at `components/paint/painter.rs:1698` while deep-scrolling YouTube.

---

## 3. Ranking of Specific Candidate Mechanisms (Simple Pages Fine, Complex Pages Broken)

1. **Missing scroll-frame invalidation / Lever C culled display-list rebuild failure — HIGHEST LIKELIHOOD.**
   - Directly and completely explains why simple (short/light) pages scroll fine, why deep-scroll on tall complex pages (YouTube) exposes a completely blank white region (both text and images missing — primitives were literally culled out of the display list at `paint_traversal.rs:60-89`), and why fixed sidebar chrome text continues to render (`root_reference_frame_id` has `cull_rects[0] == None`).
2. **WebRender tile-cache eviction / partial-present damage-rect miss (`SwapChainPartialPresent` + `buffer_age` in `paint_thread.rs:413-417, 458-521`, plus `FEATHER_IMGMEM` in `pixels/lib.rs:416-420`) — MEDIUM LIKELIHOOD.**
   - Complex pages create multiple picture-cache slices (fixed chrome + deep scrolling content + `PREFER_COMPOSITOR_SURFACE` video) and high texture pressure, stressing WebRender 0.70.1's `max_partial_present_rects: 1` damage tracker and tile cache, whereas simple pages stay on a single slice with low texture pressure.
3. **Display-list epoch mismatch — LOWEST LIKELIHOOD.**
   - `Painter::handle_new_display_list` forwards `display_list_info.epoch` directly to `transaction.set_display_list(epoch, ...)` (`painter.rs:1642, 1688`), and `PipelineDetails::display_list_epoch` (`pipeline_details.rs:71`) is only consulted for screenshot readiness (`screenshot.rs:123`), never to drop or reject WebRender frames. The only epoch gate in Paint is `FrameDelayer::pending_canvas_images` (`painter.rs:2307, 2352-2354`), which only triggers when a `<canvas>` updates asynchronously.
