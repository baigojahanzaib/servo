> **Path/spec note:** In this checkout, `components/compositing/` has been renamed to `components/paint/`, and the banked scroll-snap spec in [FEATHER_MEMORY.md](FEATHER_MEMORY.md#L13464-L13481) is under `sec-spec-comp-5` (no literal `sec-spec-scroll-snap` section exists).

---

### 1. Rest-Detection & Snap Animation in `components/paint/` — Feasibility vs. Fling Physics

Scroll handling is split across three distinct input paths with **very different** rest-detection properties:

| Input path | Exact code path | Existing physics | Rest-detection feasibility |
|---|---|---|---|
| **Touch pan & fling** | [touch.rs](components/paint/touch.rs#L471-L521), [touch.rs](components/paint/touch.rs#L654-L746), [webview_renderer.rs](components/paint/webview_renderer.rs#L406-L419), [webview_renderer.rs](components/paint/webview_renderer.rs#L976-L983) | Self-contained 0.95/frame velocity decay (`FLING_SCALING_FACTOR = 0.95`, stops at `< 3.0px` in `TouchHandler::notify_new_frame_start`, or on clamp in `process_pending_scroll_and_pinch_zoom_events`), driven by `FlingRefreshDriverObserver` ([touch.rs](components/paint/touch.rs#L867-L877)). | **Clean & deterministic — will NOT fight fling.** `Flinging -> Finished` has exact transitions (`on_touch_up` no-fling at [touch.rs](components/paint/touch.rs#L712-L715), velocity floor at [touch.rs](components/paint/touch.rs#L483-L485), boundary stop at [webview_renderer.rs](components/paint/webview_renderer.rs#L981-L983)). A snap animation can run as a `RefreshDriverObserver` ([refresh_driver.rs](components/paint/refresh_driver.rs#L133-L138)) strictly after `Finished` (or even better: predict the geometric-series resting point $\approx \frac{0.95}{0.05}(v_0 - v_{\min})$ at fling start so it doesn't coast past and bounce back). |
| **Mouse wheel / Trackpad** | [webview_renderer.rs](components/paint/webview_renderer.rs#L548-L587), [webview_renderer.rs](components/paint/webview_renderer.rs#L1297-L1304), [input_events.rs](components/shared/embedder/input_events.rs#L405-L409) | **No compositor momentum physics.** Stateless deltas push into `pending_scroll_zoom_events` (either immediately via `can_fast_path` or after script ack via `pending_wheel_events`), drained in `Painter::perform_updates` ([painter.rs](components/paint/painter.rs#L500-L527)). | **HIGH RISK — structural signal gap.** `WheelEvent` ([input_events.rs](components/shared/embedder/input_events.rs#L405-L409)) carries **only** `delta: WheelDelta { x, y, z, mode }` and `point` — **zero OS gesture/momentum phase** (`Began`/`Ended`/`MomentumEnded`). On macOS & Windows Precision Touchpads, the OS itself injects decaying momentum `WheelEvent`s for 0.5–2s. Without phase metadata, a debounce timer (`TimerRefreshDriver::queue_timer`, [refresh_driver.rs](components/paint/refresh_driver.rs#L325-L332)) cannot distinguish "finger paused on trackpad" from "OS momentum ending" from "mouse detent complete" — firing too early fights OS momentum or active slow drags. Also, debounce must gate on `pending_wheel_events.is_empty()` ([webview_renderer.rs](components/paint/webview_renderer.rs#L107)) so non-passive listener round-trips don't trigger premature rest. |
| **Keyboard scroll** | [painter.rs](components/paint/painter.rs#L1554-L1568), [webview_renderer.rs](components/paint/webview_renderer.rs#L1064-L1121) | Bypasses `pending_scroll_zoom_events` entirely; calls `root_pipeline.scroll_tree.scroll_node_or_ancestor` directly. | **Easy to miss if forgotten**, trivial to hook directly after `scroll_viewport_by_delta`. |

**Bottom line on Q1:** Touch fling is **not** the threat — `TouchHandler` is ~15 lines of simple exponential decay. **Trackpad/wheel rest-detection without OS gesture phase is the real risk** of fighting the user.

---

### 2. Stress-Testing the Three Correctness Hazards

#### (a) Cancel-on-input mid-animation — **Tractable**
- All scroll-producing paths converge in `WebViewRenderer` / `Painter`:
  - `on_touch_down` ([webview_renderer.rs](components/paint/webview_renderer.rs#L641-L652)) — cancel immediately.
  - `InputEvent::Wheel` ([webview_renderer.rs](components/paint/webview_renderer.rs#L548-L587) / [L1297-L1304](components/paint/webview_renderer.rs#L1297-L1304)) — cancel when a non-prevented wheel scroll is queued (avoids canceling on `preventDefault()`'d zoom/canvas gestures).
  - `scroll_viewport_by_delta` ([webview_renderer.rs](components/paint/webview_renderer.rs#L1064)) and `Painter::scroll_node_by_delta` ([painter.rs](components/paint/painter.rs#L1511-L1552)) — cancel immediately.
- **Subtlety to avoid:** `FlingRefreshDriverObserver` runs inside `Painter::render` → `notify_will_paint` ([painter.rs](components/paint/painter.rs#L636)) and enqueues into `pending_scroll_zoom_events` for the *next* `perform_updates`. A snap animation should apply directly (or purge any queued snap step on cancel) so one stale step never fires after input arrives, and must call `send_scroll_positions_to_layout_for_pipeline` ([webview_renderer.rs](components/paint/webview_renderer.rs#L276-L304)) on tick/cancel/finish so Layout doesn't stay stale.

#### (b) Layout changes invalidating snap points — **Tractable, with two concrete traps**
- On reflow, `Painter::handle_new_display_list` ([painter.rs](components/paint/painter.rs#L1633-L1636)) calls `PipelineDetails::install_new_scroll_tree_and_iframes` ([pipeline_details.rs](components/paint/pipeline_details.rs#L127-L136)):
  ```rust
  let old_scroll_offsets = self.scroll_tree.scroll_offsets();
  self.scroll_tree = new_scroll_tree;
  self.scroll_tree.set_all_scroll_offsets(&old_scroll_offsets);
  ```
- Because Paint preserves its own `old_scroll_offsets` across new display lists (clamping via `scroll_range()`), an in-flight snap animation won't be clobbered by stale Layout offsets.
- **Trap 1 (mid-animation target invalidation):** `install_new_scroll_tree_and_iframes` must inspect active snap animations for that `pipeline_id` — if the node vanished, `scroll-snap-type` became `none`, or snap areas moved, cancel or re-resolve against the new `ScrollTree`.
- **Trap 2 (missing snap-area identity in spec):** `sec-spec-comp-5` proposes storing only `Vec<LayoutRect>` + alignment flags ([FEATHER_MEMORY.md](FEATHER_MEMORY.md#L13468)). Without an element/fragment identity tag (e.g., `Tag` / `u64` from `BoxFragment.base.tag`), post-layout re-snapping when DOM content is inserted above the viewport cannot stay anchored to the previously snapped element and will jump to the wrong slide. Adding a `u64` tag per snap area fixes this cheaply.

#### (c) Programmatic instant scroll triggering re-snap — **STRUCTURAL TRAP in the current spec**
- Trace what `window.scrollTo({ top: y, behavior: 'instant' })` / `el.scrollTop = y` actually does today:
  1. `Window::perform_a_scroll` ([window.rs](components/script/dom/window/window.rs#L2731-L2788)) ignores `_behavior: ScrollBehavior` (all programmatic scrolls are instant) and runs a **synchronous** `self.reflow(cx, ReflowGoal::UpdateScrollNode(scroll_id, offset))`.
  2. `Layout::set_scroll_offset_from_script` ([layout_impl.rs](components/layout/layout_impl.rs#L2024-L2050)) mutates **Layout's** `stacking_context_tree.paint_info.scroll_tree` synchronously, then sends an **async** `paint_api.scroll_node_by_delta(...)` to Paint ([painter.rs](components/paint/painter.rs#L1511-L1552)). `Painter::scroll_node_by_delta` **never** sends `SetScrollStates` back to Layout.
- **The trap:** If snap resolution lives only in `components/paint/webview_renderer.rs` (as `sec-spec-comp-5` sketches), then:
  - `el.scrollTo({ top: 130, behavior: 'instant' }); el.scrollTop;` reads **Layout's** `ScrollTree` synchronously and returns `130` (unsnapped), failing most WPT `css/css-scroll-snap/` tests.
  - Re-snapping asynchronously in `Painter::scroll_node_by_delta` causes split-brain offsets between Layout and Paint, double `scroll` events, and races against `handle_new_display_list`.
- **Clean fix:** Put pure snap-point resolution on `ScrollableNodeInfo` / `ScrollTree` in **[components/shared/paint/display_list.rs](components/shared/paint/display_list.rs#L226-L331)**. Both Layout and Paint already share this exact struct! `Layout::set_scroll_offset_from_script` can snap **synchronously** in Layout's `ScrollTree` and forward the **already-snapped** offset via `scroll_node_by_delta` (which simply applies it and cancels any in-flight compositor snap animation, with zero re-snap/animation).

---

### 3. Nested Snap Containers — Any Structural Blocker?

**No hard blocker**, because `ScrollTree` ([display_list.rs](components/shared/paint/display_list.rs#L480-L606)) is a proper parent-linked tree per pipeline, and cross-pipeline (iframe) chaining is already handled in `WebViewRenderer::scroll_node_at_device_point` ([webview_renderer.rs](components/paint/webview_renderer.rs#L1029-L1057)). However, there are **three real edge traps** in the current code:

1. **Non-overflowing scroll containers are elided from `ScrollTree` ([stacking_context.rs](components/layout/display_list/stacking_context.rs#L1180-L1190)):**
   When `content_rect` fits inside `clip_rect`, Servo skips `define_scroll_frame`. Per CSS Scroll Snap, a box with `overflow: auto/scroll/hidden` is *still* a scroll container that **blocks** its descendants' `scroll-snap-align` from registering on an outer snap container. Layout collection must check the ancestor's `overflow` style (not merely `ScrollTreeNode` presence) so inner snap areas don't leak into an outer snap container.
2. **2D diagonal trackpad deltas break orthogonal nested snap containers ([display_list.rs](components/shared/paint/display_list.rs#L275-L288)):**
   `ScrollableNodeInfo::scroll_to_offset` returns `Some(self.offset)` (halting ancestor chaining in `scroll_node_or_ancestor_inner`, [L537-L554](components/shared/paint/display_list.rs#L537-L554)) if **either** axis moves by even `0.1px`, dropping the remaining axis's delta. Touch mitigates this via `PanPolicy::Lock` ([touch.rs](components/paint/touch.rs#L139-L151)), but trackpad `WheelEvent` has no axis lock — a vertical scroll with tiny horizontal noise `(dx=0.5, dy=30)` over a horizontal snap carousel inside a vertical snap feed (X/YouTube/Google) gets swallowed by the inner carousel and snaps back instead of scrolling the outer feed.
3. **Key active snap state by `(PipelineId, ExternalScrollId)` (not a single slot):**
   Because a gesture can scroll an inner container to its boundary and then chain to an outer container (even across an iframe pipeline boundary), track the set of scrolled `(PipelineId, ExternalScrollId)`s per gesture so both inner and outer snap containers can settle independently.

---

### 4. Verdict & Risk-Minimizing Implementation Order

**Verdict: CONDITIONAL GO.** The ~2.5–3.5d scope is realistic **if and only if** you revise two architectural points in `sec-spec-comp-5` up front:
1. Place snap data + pure snap resolution in **`components/shared/paint/display_list.rs`** (shared by Layout and Paint) instead of Paint-only — eliminates the programmatic scroll split-brain and lets WPT pass synchronously.
2. Treat **wheel/trackpad rest-detection** as its own gated final step — do not ship a blind short debounce without OS `WheelEvent` phase or explicit trackpad testing.

#### Recommended Order (lowest risk of fighting the user)

1. **Step 1 — Shared data model + Layout snap-area collection (~1d)**
   - Add `scroll_snap_type`, `scroll_padding`, and `Vec<SnapArea>` (`rect` with `scroll-margin` applied, `align_x/y`, `stop`, fragment `Tag` identity) to `ScrollableNodeInfo` ([display_list.rs](components/shared/paint/display_list.rs#L226)).
   - Collect in [stacking_context.rs](components/layout/display_list/stacking_context.rs#L1180-L1237) in the nearest scroll container's local content coordinates, stopping at non-overflowing `overflow != visible/clip` boxes.
   - *Risk: zero (inert data).*

2. **Step 2 — Pure snap resolver + synchronous programmatic & post-layout re-snap (~0.5–1d)**
   - Implement nearest-valid snap target selection on `ScrollableNodeInfo` (`mandatory`/`proximity`, `start`/`center`/`end`, oversized-area handling, clamping to `scroll_range()`).
   - Hook into `Layout::set_scroll_offset_from_script` ([layout_impl.rs](components/layout/layout_impl.rs#L2024)) for instant programmatic scroll and into reflow (`install_new_scroll_tree_and_iframes` / layout) using the stored fragment `Tag` to stay anchored on layout changes.
   - *Payoff: passes the majority of WPT `css/css-scroll-snap/` deterministically with **0% risk** of fighting interactive user scrolling.*

3. **Step 3 — Compositor snap animator + universal cancel-on-input + Touch/Keyboard triggers (~1d)**
   - Add per-`(PipelineId, ExternalScrollId)` snap animation state on `WebViewRenderer` ticked via `RefreshDriverObserver` ([refresh_driver.rs](components/paint/refresh_driver.rs#L133)), calling `send_scroll_positions_to_layout_for_pipeline` on progress/cancel/end.
   - Wire **cancel-on-input first** across touch-down, non-prevented wheel, keyboard, `Painter::scroll_node_by_delta`, and `install_new_scroll_tree_and_iframes`.
   - Trigger from deterministic rest points: `TouchSequenceState` reaching `Finished` (and `scroll_viewport_by_delta` for keyboard).

4. **Step 4 — Wheel / Trackpad rest-detection (gated, ~0.5–1d)**
   - **Best path:** Plumb optional `WheelPhase` (`Started`/`Changed`/`Ended`/`MomentumEnded`) from the embedder (`winit::event::TouchPhase`) onto `WheelEvent` ([input_events.rs](components/shared/embedder/input_events.rs#L406)) so trackpads snap strictly on OS gesture/momentum end, falling back to a `TimerRefreshDriver::queue_timer` (~150ms) debounce *only* for discrete mice (`phase: None`), gated on `pending_wheel_events.is_empty()`.
   - **If embedder API can't change yet:** Gate wheel debounce (180–200ms, instant cancel on any delta) behind a pref until verified on a real macOS/Windows precision trackpad, and fix diagonal delta swallowing in `ScrollableNodeInfo::scroll_to_offset` ([display_list.rs](components/shared/paint/display_list.rs#L275-L282)) for nested carousels.
