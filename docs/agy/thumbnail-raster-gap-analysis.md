# Thumbnail Rasterization Gap — Deep Code Analysis

> Written incrementally against `feather-engine` (`agy-audit-2` / `e22eef6d13e`).

---

## 1. Complete Mechanism Trace for Late-Decoding `<img>` (Resolving the Contradiction)

### Key Correction to the Preliminary Static Analysis
The preliminary note in `thumbnail-raster-gap-evidence.md` assumed:
> `NodeDamage::Other -> restyle with no style change -> LayoutDamage::Repaint at most -> BoxDamageAction::None`

**That assumption is incorrect.** In stock Servo (and this fork), `NodeDamage::Other` does **not** map to `Repaint`-only damage. It unconditionally injects `RestyleDamage::reconstruct()` — the all-ones `0xFFFF` bitmask — which **does** trigger full box reconstruction (`BoxDamageAction::TryRebuild`), `ReplacedContents` re-capture, fragment rebuild (`Fragment::Image`), stacking-context rebuild, and display-list rebuild.

This immediately resolves the contradiction between the static theory and the minimal repros: late-decoding `<img>` elements **do** reconstruct their box and emit `Fragment::Image` via `NodeDamage::Other`, without needing `ImageResolver::pending_images` (which is only used for CSS `background-image`/`content: url()` and `<svg>`/`<object>`, NOT `<img>` elements — `<img>` reads `node.as_image()` directly from `HTMLImageElement::current_request`).

### Exact End-to-End Chain (with `file:line` & Damage Bits)

1. **Image decode & WebRender upload (Net/ImageCache)**:
   - When the raster image finishes decoding in `components/net/image_cache.rs`, `set_webrender_image_key` (`components/net/image_cache.rs:157-180`) uploads raw pixels via `paint_api.add_image(image_key, descriptor, data, should_be_cached)` (`:178`) and sets `image.id = Some(image_key)` (`:179`).
   - `ImageCache` notifies the `HTMLImageElement` listener on `ScriptThread` with `ImageResponse::Loaded(image, url)`.

2. **DOM state update & dirtying (`HTMLImageElement`)**:
   - `HTMLImageElement::process_image_response` (`components/script/dom/html/embedded_content/htmlimageelement.rs:524-547`) calls `handle_loaded_image` (`:488-504`).
   - `handle_loaded_image` stores `current_request.metadata = Some(image.metadata())` (`:491`), `current_request.image = Some(image)` (`:493`), `current_request.state = State::CompletelyAvailable` (`:494`), and calls:
     ```rust
     self.upcast::<Node>().dirty(cx.no_gc(), NodeDamage::Other); // htmlimageelement.rs:502
     ```
     (Same `NodeDamage::Other` call on synchronous available-image cache hit at `htmlimageelement.rs:1045` and pending-request upgrade at `htmlimageelement.rs:1363`.)

3. **`NodeDamage::Other` -> `RestyleDamage::reconstruct()` (`0xFFFF`)**:
   - `Node::dirty` (`components/script/dom/node/node.rs:1016-1048`) increments node/document version (`rev_version`, `:1017`), returns early if `!self.is_connected()` (`:1018-1020`), and for `NodeTypeId::Element(_)` calls `element.restyle(no_gc, NodeDamage::Other)` (`:1039`).
   - `Element::restyle` (`components/script/dom/element/element.rs:406-427`):
     - Creates/fetches `PendingRestyle` in `document.pending_restyles` (`:408`, `components/script/dom/document/document.rs:5311-5319`).
     - Inserts `RestyleHint::RESTYLE_SELF` (`:412`).
     - On `NodeDamage::Other` (`:422-425`):
       - Calls `doc.note_dirty_element(no_gc, self)` (`components/script/dom/document/document.rs:1003-1060`), setting `NodeFlags::HAS_DIRTY_DESCENDANTS` along the flat-tree ancestor chain up to `document.dirty_root` (updating `dirty_root` to the LCA).
       - Inserts `RestyleDamage::reconstruct()` into `restyle.damage` (`:424`).
   - `ServoRestyleDamage::reconstruct()` (`stylo/style/servo/restyle_damage.rs:107-111`) returns `ServoRestyleDamage::from_bits_retain(u16::MAX)` = **`0xFFFF` (`0b1111_1111_1111_1111`)**.
   - In `LayoutDamage` (`components/shared/layout/layout_damage.rs:12-38`), `0xFFFF` sets **every** bit:
     - `Repaint` (`0b0001`)
     - `RebuildStackingContextTree` (`0b0011`)
     - `RecalculateOverflow` (`0b0111`)
     - `Relayout` (`0b1111`)
     - `DescendantHasBoxDamage` (`0b0011_1111_1111_0000`)
     - `BoxDamage` (`0b1111_1111_1111_0000`)
     - `DescendantCollectedAsLayoutRoot` (`0b0100_0000_0000_0000`)
     - `RecomputeInlineContentSizes` (`0b1000_0000_0000_0000`)

4. **Rendering scheduling & Reflow request**:
   - `Document::needs_rendering_update` (`components/script/dom/document/document.rs:3687-3706`) checks `!self.restyle_reason(no_gc).is_empty()` (`:3701`). `restyle_reason` (`:1395-1415`) returns `RestyleReason::PendingRestyles` (because `pending_restyles` is non-empty, `:1410-1412`) and `RestyleReason::DOMChanged` (if document root has `HAS_DIRTY_DESCENDANTS`, `:1404-1408`).
   - `Window::reflow` (`components/script/dom/window/window.rs:2895-2929`) drains `pending_restyles` (`:2914`) and takes `dirty_root` (`:2915-2919`), packaging them into `ReflowRequestRestyle`.

5. **Restyle traversal (preserving `0xFFFF` damage)**:
   - `LayoutThread::handle_reflow` (`components/layout/layout_impl.rs:1289`): `can_skip_reflow_request_entirely` (`:1051-1055`) returns `false` because `reflow_request.restyle.is_some()`.
   - `LayoutThread::restyle_and_build_trees` (`layout_impl.rs:1579-1730`):
     - `SnapshotSetter::new` (`layout_impl.rs:2404-2440`) copies `style_data.hint.insert(restyle.hint)` (`:2434`) and `style_data.damage = restyle.damage` (`:2435` -> `0xFFFF`) onto each already-styled element.
     - `RecalcStyle::pre_traverse` + `driver::traverse_dom` (`layout_impl.rs:1673-1686`): Stylo's `should_traverse` (`stylo/style/traversal.rs:205-214`) returns `true` when `!data.hint.is_empty()` or `!data.damage.is_empty()`. During `recalc_style_at` (`stylo/style/traversal.rs:339-376`), `compute_style` ORs style-diff damage onto `data.damage` (`stylo/style/matching.rs:827`: `*damage |= difference.damage`) — even with **zero CSS style change**, `data.damage` remains **`0xFFFF`**.

6. **Damage propagation & Box reconstruction**:
   - `compute_damage_and_rebuild_box_tree` (`components/layout/traversal.rs:99-148`) walks from `dirty_root` down via `compute_damage_and_rebuild_box_tree_below_dirty_root` (`:196-252`).
   - At the `<img>` element (`:208-214`), `element_damage = LayoutDamage::from(std::mem::take(&mut element_data.damage))` = `0xFFFF`.
   - `ElementDamageSet::box_damage_action` (`traversal.rs:484-529`): `element_and_children_damage.contains(LayoutDamage::DescendantHasBoxDamage)` (`:496`) is `true` -> returns **`BoxDamageAction::TryRebuild`** (`:497`).
   - `ElementDamageSet::apply_damage` (`traversal.rs:363-380`) calls `self.node.rebuild_box_tree_from_independent_formatting_context(layout_context)` (`components/layout/dom.rs:893-1069`):
     - For `display: inline` / `inline-block` `<img>`, it hits `LayoutBox::InlineLevel(InlineItem::Atomic(atomic_box, ..))` (`dom.rs:1002-1013`); for `display: block`, `LayoutBox::BlockLevel(BlockLevelBox::Independent(..))` (`dom.rs:938-964`); for flex items, `LayoutBox::FlexLevel(FlexLevelBox::FlexItem(..))` (`dom.rs:1019-1028`). (For grid items `TaffyItemBox`, `:1065` returns `false`, falling through to `invalidate_for_rebuild()` at `traversal.rs:378`, which unsets boxes and rebuilds the ancestor container.)
     - Calls `IndependentFormattingContext::rebuild` (`components/layout/formatting_contexts.rs:141-172`), which calls `Contents::for_element` -> `ReplacedContents::for_element` (`components/layout/replaced.rs:183-261`) -> `node.as_image()` (`components/layout/dom.rs:625-644`) -> `self.image_data()` (`components/script/layout_dom/servo_layout_node.rs:286`). This captures the newly loaded `Image` into `ReplacedContentKind::Image(ImageInfo { image: Some(image), .. })` and clears cached fragments (`formatting_contexts.rs:169`).
     - Returns `true` -> `apply_damage` returns `LayoutDamage::Relayout | LayoutDamage::RecomputeInlineContentSizes` (`traversal.rs:372`).
   - Ancestors either collect a `LayoutRoot` (`traversal.rs:420-442`, returning `RecalculateOverflow | DescendantCollectedAsLayoutRoot | RecomputeInlineContentSizes`) or propagate `Relayout` (`traversal.rs:391-419`). Because `RecalculateOverflow` (`0b0111`) and `Relayout` (`0b1111`) are both supersets of `RebuildStackingContextTree` (`0b0011`) and `Repaint` (`0b0001`), the returned `damage` at `layout_impl.rs:1704` contains **both** `RebuildStackingContextTree` and `Repaint`.

7. **Fragment rebuild, StackingContextTree rebuild, DisplayList rebuild, and WebRender frame**:
   - `layout_impl.rs:1724-1729`: sets `self.need_new_stacking_context_tree.set(true)` and `self.need_new_display_list.set(true)`.
   - `layout_impl.rs:1766-1802`: runs either `layout_root.try_layout(&layout_context)` or full `box_tree.layout(...)`. During layout of the rebuilt `ReplacedContents`, `ReplacedContents::make_fragments` (`components/layout/replaced.rs:521-575`) resolves `image_info.image` via `image_resolver.image_key_from_cached_image` (`components/layout/context.rs:289-302` -> `raster_image.id`) and emits `Fragment::Image(Arc::new(ImageFragment { image_key: Some(image_key), .. }))` (`replaced.rs:556-570`).
   - `layout_impl.rs:1448-1453`: when `ReflowGoal::UpdateTheRendering` runs, `build_stacking_context_tree_for_reflow` (`:1830-1841`) rebuilds `StackingContextTree`, and `build_display_list` (`:1897-1998`) calls `DisplayListBuilder::build` -> `PaintTraversal::traverse_replaced_content` (`components/layout/display_list/paint_traversal.rs:552-585`) -> `DisplayListBuilder::visit_image` (`components/layout/display_list/mod.rs:1046-1118`) -> `self.wr().push_image(..., image_key, ...)` (`:1110-1117`), then sends `PaintMessage::SendDisplayList` (`layout_impl.rs:1981-1985`).
   - `ScriptThread::update_the_rendering` sees `ReflowPhasesRun::BuiltDisplayList.needs_frame()` and sends `PaintMessage::GenerateFrame` -> `Painter::generate_frame_for_script` -> WebRender renders the frame.

**Summary for Q1**: Stock Servo's `NodeDamage::Other` path is **not** insufficient (`Repaint`-only). It already performs full box reconstruction (`0xFFFF` -> `TryRebuild` -> `ReplacedContents::for_element` -> `Relayout` -> `Fragment::Image` -> `SendDisplayList` -> `GenerateFrame`). The YouTube blank-thumbnail bug is therefore **not** a missing-damage-bit bug in `HTMLImageElement::handle_loaded_image`; it is a failure where either (a) the `NodeDamage::Other` invalidation is dropped/bypassed before box reconstruction, OR (b) the display-list / frame update after reconstruction fails to include or present the newly built `Fragment::Image` on scroll exposure.

---

## 2. Why Minimal Repros Paint Late Images Correctly vs. What Differs on YouTube

Because Section 1 proved that `NodeDamage::Other` already triggers `RestyleDamage::reconstruct()` (`0xFFFF`) -> `BoxDamageAction::TryRebuild` -> `ReplacedContents::for_element` -> `Relayout` -> `Fragment::Image` -> `SendDisplayList` -> `GenerateFrame`, **every simple/minimal repro (static, `loading=lazy`, IO-triggered `src`-set, 3s-delayed delivery) works out of the box** on the exact stock Servo path.

Four concrete architectural differences separate YouTube search results from the minimal repros:

1. **Multi-slice WebRender compositing + Lever D `SwapChainPartialPresent` (`paint_thread.rs:413-417, 458-521`)**:
   - Minimal repros have a single scrolling picture-cache slice and low frame churn.
   - YouTube creates multiple picture-cache slices (fixed top bar, fixed left sidebar, scrolling feed, horizontal Shorts shelf, video/preview surfaces) under `CompositorConfig::Draw { max_partial_present_rects: 1, draw_previous_partial_present_regions: true }` with `buffer_age` tracking (`paint_thread.rs:442-478, 501-521`).
   - Initial viewport paints with `buffer_age == 0` (full clear + full render). First scroll exposure generates APZ scroll damage across the entire scrolled slice, painting text/badges/metadata. Late-arriving thumbnails arrive **after scrolling stops** on a stationary slice, where a dropped/collapsed partial-present dirty rect leaves the previously-white region un-blitted until a subsequent scroll-wiggle forces full-slice APZ redraw.

2. **`position: absolute` thumbnail wrapper triggers `LayoutRoot::try_layout` (`layout_root.rs:40-123`) instead of full `FragmentTree` layout**:
   - In minimal repros, `<img>` elements are in-flow, so `LayoutRoot::try_from` (`layout_root.rs:44`) returns `Err(())`, `LayoutDamage::Relayout` propagates to root, and `BoxTree::layout` rebuilds the entire `FragmentTree`.
   - On YouTube, regular `ytd-video-renderer` thumbnails wrap `<yt-image><img ...></yt-image>` inside `<a id="thumbnail">` which is **`position: absolute; inset: 0`** inside `<ytd-thumbnail>` (`position: relative`).
   - Consequently, `<img>` completion (`NodeDamage::Other` -> `TryRebuild` -> `Relayout`) is **intercepted at `<a id="thumbnail">` by `BoxDamageAction::CollectLayoutRoot`** (`traversal.rs:500-505`), taking the partial-layout path (`layout_impl.rs:1740-1775` -> `LayoutRoot::try_layout` -> `LayoutRootLayoutInputs::layout` at `positioned.rs:1209-1234`) rather than full `BoxTree::layout`.

3. **Interleaved `ReflowGoal::LayoutQuery` storm (74+ reflows/sec) + `running_animations` wake-up gap (`script_thread.rs:1335-1337`)**:
   - Minimal repros have no competing `getBoundingClientRect()` / `offsetTop` storm and no concurrent CSS/rAF animations.
   - On YouTube, JS layout queries constantly drain `pending_restyles` and `dirty_root` (`window.rs:2914-2919`), running `restyle_and_build_trees` (building `Fragment::Image` and setting `need_new_display_list = true` at `layout_impl.rs:1728`) **without** running `build_display_list` (`layout_impl.rs:1903-1907`). The actual display-list rebuild is deferred to a future `UpdateTheRendering` tick — which is vulnerable to the `running_animations && built_any_display_lists` early-return at `script_thread.rs:1335-1337` and `#231` tick coalescing.

4. **Lever C viewport-margin culling (`display_list/mod.rs:292-371`, `paint_traversal.rs:60-89`) + `overflow: hidden` scroll-tree elision (`stacking_context.rs:1177-1190`)**:
   - Minimal repros are short enough that most/all items remain inside `root_cull_rect` (`margin_y = max(2 * viewport_h, 1600px)`), and have no nested `overflow: hidden` / horizontal-scroll containers (`ytd-thumbnail`, Shorts shelf).
   - On YouTube, deep scrolling relies on `#229` to trigger a display-list rebuild on scroll; **scroll-wiggle (up 6 clicks, down 6)** does NOT reconstruct `BoxTree` or `FragmentTree` — it ONLY forces `SetScrollStates` -> `maybe_invalidate_culled_display_list_for_scroll` (`layout_impl.rs:2000-2022`) -> `need_new_display_list = true` -> `build_display_list` + `RenderReasons::APZ` frame generation!
   - **Critical deduction from scroll-wiggle**: Because scroll-wiggle makes the thumbnails paint immediately **without** re-firing `handle_loaded_image` or reconstructing `BoxTree`, the `Fragment::Image` with a valid `WebRenderImageKey` was **already present in `FragmentTree`** (or `StackingContextTree`) before the wiggle — proving the drop occurs downstream of `handle_loaded_image` -> `BoxTree`/`FragmentTree` (at display-list scheduling, display-list inclusion/culling, or WebRender frame/partial-present compositing).

---

## 3. Ranked Hypotheses: What Still Drops Image Invalidation on Complex Pages Post-`#229` + `#231`

### Rank 1 (HIGHEST): `PaintThread` Lever D `SwapChainPartialPresent` (`max_partial_present_rects: 1` + `buffer_age`) Drops Stationary Late-Image Tile Blits
- **Exact code refs**:
  - `components/paint/paint_thread.rs:413-417` (`CompositorConfig::Draw { max_partial_present_rects: 1, draw_previous_partial_present_regions: true, partial_present: Some(Box::new(SwapChainPartialPresent)) }`)
  - `components/paint/paint_thread.rs:442-478` (sync `Render`: `buffer_age` calculation, skips `clear_background` when `buffer_age != 0`, `renderer.render(size, buffer_age)`)
  - `components/paint/paint_thread.rs:501-521` (async `RenderAsync`: same `buffer_age` partial-present path)
- **Mechanism**:
  - First scroll exposure generates APZ scroll damage across the whole scrolled picture-cache slice -> text/badges/metadata paint, and unloaded `<img>` slots paint as white rectangles.
  - When `<img>` finishes decoding 200–500ms later, `NodeDamage::Other` rebuilds the box, fragment, stacking-context tree, and display list (`SendDisplayList` + `GenerateFrame(RenderReasons::SCENE)`).
  - Under `max_partial_present_rects: 1` with `buffer_age > 0` across multiple swap-chain surfaces and multiple picture-cache slices (fixed sidebar + main feed + Shorts shelf), if WebRender's `BufferDamageTracker` collapses/misses the single partial-present rect for the stationary `ytd-video-renderer` tile (or a subsequent small UI/cursor/spinner frame overwrites the single dirty rect), the newly rasterized thumbnail is never blitted into the swap-chain buffer.
- **Explains every observation**:
  - Initial viewport works (`buffer_age == 0`).
  - `FEATHER_IMGMEM=0` still reproduces.
  - `complete=true`, `naturalWidth=720`, valid `500x281` rect.
  - **Selective healing (40s idle)**: Shorts-shelf has its own slice / periodic preview/badge/timer repaints that dirty its region; stationary `ytd-video-renderer` cards have no further damage.
  - **Scroll-wiggle (up 6 clicks, down 6)**: APZ scroll immediately invalidates the entire scrolled slice -> all `ytd-video-renderer` thumbnails blit in full color immediately.
- **1-line diagnostic test**: Force `buffer_age = 0` at `components/paint/paint_thread.rs:468, 511` (and/or disable `compositor_config` at `:413-417`). If thumbnails paint on first decode without scroll-wiggle, Rank 1 is confirmed 100%.

### Rank 2 (HIGH): `ScriptThread::maybe_schedule_rendering_opportunity_after_ipc_message` Early Return (`running_animations && built_any_display_lists`) Strands `need_new_display_list = true`
- **Exact code refs**:
  - `components/script/event_loop/script_thread.rs:1332-1337`:
    ```rust
    if running_animations && built_any_display_lists {
        return;
    }
    ```
  - `components/layout/layout_impl.rs:1728` (`self.need_new_display_list.set(true)` during `LayoutQuery` reflows), `:1903-1907` (`build_display_list` returns `false` on `LayoutQuery`), `:1085` (`can_skip_reflow_request_entirely`).
  - `components/script/dom/window/window.rs:2895-2929` (sync `LayoutQuery` drains `pending_restyles` + `dirty_root`).
  - `components/script/dom/document/document.rs:3700-3706` (`needs_rendering_update` checks `layout().needs_new_display_list()`).
- **Mechanism**:
  - On turn $T$, `update_the_rendering` runs `build_display_list` for the scroll-exposed text (`built_any_display_lists = true`), then runs a microtask checkpoint (`script_thread.rs:1298`).
  - If `handle_loaded_image` -> `dirty(NodeDamage::Other)` (and/or a JS `LayoutQuery` draining `pending_restyles` and setting `need_new_display_list = true`) occurs in the same turn while `running_animations == true`, `maybe_schedule_rendering_opportunity_after_ipc_message` (`script_thread.rs:1335-1337`) **skips scheduling the 16.67ms fallback timer**, assuming Paint's `RefreshDriver` will send `TickAllAnimations`.
  - If `#231` coalesced/suppressed `TickAllAnimations` or the CSS animation/shimmer ends without another `TickAllAnimations`, `need_new_display_list` remains `true` (with `Fragment::Image` already built in `FragmentTree`!) and `ScriptThread` parks idle — until scroll-wiggle sends `SetScrollStates`, which sets `pending_scroll_events` (`document.rs:3722`) and wakes `update_the_rendering` -> `build_display_list`!
- **Note on selective healing**: By itself, once *any* `build_display_list` runs (e.g. when Shorts-shelf healed at 40s), all already-built `Fragment::Image` nodes in the viewport would be emitted together — so Rank 2 alone cannot explain Shorts-shelf healing *without* `ytd-video-renderer` healing unless `ytd-video-renderer`'s `Fragment::Image` wasn't built yet at 40s OR Rank 2 is combined with Rank 1 or Rank 3.
- **1-line diagnostic test**: Log `self.need_new_display_list.get()` in `LayoutThread::build_display_list` (`layout_impl.rs:1919`) and `running_animations && built_any_display_lists` at `script_thread.rs:1335` when thumbnails are blank.

### Rank 3 (MEDIUM): `LayoutRoot::try_layout` Partial-Layout Path (`position: absolute` `a#thumbnail`) + `StackingContextTree` / Lever C `is_box_culled` Interaction
- **Exact code refs**:
  - `components/layout/traversal.rs:420-442, 500-505` (`BoxDamageAction::CollectLayoutRoot` on `position: absolute` `<a id="thumbnail">`).
  - `components/layout/layout_root.rs:40-62, 65-123` (`LayoutRoot::try_from`, `LayoutRoot::try_layout`).
  - `components/layout/positioned.rs:1209-1234` (`LayoutRootLayoutInputs::layout` mutates `shared_fragment.borrow_mut().fragment = Some(Fragment::Box(box_fragment))`).
  - `components/layout/layout_impl.rs:1724-1775` (`damage` is `RecalculateOverflow | DescendantCollectedAsLayoutRoot`, clears scrollable overflow at `:1748`, runs `layout_root.try_layout` at `:1768`).
  - `components/layout/display_list/paint_traversal.rs:60-89` (`is_box_culled` tests `border_rect().union(&scrollable_overflow())`).
- **Mechanism**:
  - Unlike minimal repros (in-flow `<img>`), YouTube's `ytd-video-renderer` places `<img>` inside `position: absolute` `<a id="thumbnail">`, which is the **only** layout case in Servo that triggers `CollectLayoutRoot` -> `LayoutRoot::try_layout` (`layout_root.rs:44`).
  - If `LayoutRoot::try_layout` runs during a `LayoutQuery` or `UpdateTheRendering` and either (a) an intermediate box's `LayoutBoxBase` cache wasn't invalidated, or (b) `clear_scrollable_overflow()` (`layout_impl.rs:1748`) + Lever C's `is_box_culled` (`paint_traversal.rs:75-78`) miscomputes bounds for the hoisted `Fragment::LayoutRoot`, then `ytd-video-renderer` thumbnails are skipped during `PaintTraversal` while in-flow Shorts-shelf thumbnails (which take full `BoxTree::layout`) heal cleanly.
  - Note: Under pure `LayoutRoot::try_layout` -> `shared_fragment` mutation, `need_new_stacking_context_tree` and `need_new_display_list` *are* set (`RecalculateOverflow = 0b0111` contains both `0b0011` and `0b0001`), so this hypothesis requires verifying whether `Fragment::Image` is actually present in `box_fragment.children` after `try_layout` and whether `is_box_culled` returns `true` for `<a id="thumbnail">` before scroll-wiggle.
- **1-line diagnostic test**: Temporarily return `Err(())` from `LayoutRoot::try_from` (`components/layout/layout_root.rs:44`) to force full `FragmentTree` layout on `position: absolute` subtrees, and log `is_box_culled` for `FragmentFlags::IS_REPLACED` boxes.

### Rank 4 (LOW-MEDIUM): `FrameDelayer::pending_canvas_images` Suppressing `RenderReasons::SCENE` (`painter.rs:1688-1703`)
- **Exact code refs**: `components/paint/painter.rs:1688-1691` (`handle_new_display_list` does not call `generate_frame`), `painter.rs:1694-1703` (`generate_frame_for_script` returns early if `!self.frame_delayer.needs_new_frame()`), `painter.rs:1359-1362` (APZ scroll calls `generate_frame(ANIMATED_PROPERTY | APZ)` unconditionally, bypassing `frame_delayer`).
- **Mechanism**: If any `<canvas>` epoch in the pipeline stalls in `frame_delayer.pending_canvas_images`, all `RenderReasons::SCENE` frames after `SendDisplayList` are dropped until scroll-wiggle fires `RenderReasons::APZ`. Ranked lower because `FrameDelayer` is pipeline-wide and wouldn't explain Shorts-shelf healing independently of `ytd-video-renderer`.

### Rank 5 (LATENT BUG FOUND, NOT THIS SYMPTOM): `Window::pending_image_notification` Callback-Map Clobber (`window.rs:881-898`)
- **Exact code refs**: `components/script/dom/window/window.rs:881` (`std::mem::take(&mut *self.pending_image_callbacks.borrow_mut())`) and `:898` (`std::mem::replace(&mut *self.pending_image_callbacks.borrow_mut(), images)`).
- **Mechanism**: Any new image listener registered synchronously inside an `img.onload` handler is silently overwritten and dropped when `:898` restores the taken map. Doesn't explain `complete=true, naturalWidth=720` (Elimination #2), but should be fixed by merging rather than replacing.

---

## 4. Minimal Correct Fix Design

### First: Do NOT "Strengthen" `NodeDamage::Other` (It Already Reconstructs!)
Because Section 1 proved that `NodeDamage::Other` (`htmlimageelement.rs:502, 1045, 1363`) **already** maps to `RestyleDamage::reconstruct()` (`0xFFFF`, `element.rs:424` -> `stylo/style/servo/restyle_damage.rs:110`) -> `BoxDamageAction::TryRebuild` (`traversal.rs:497`) -> `IndependentFormattingContext::rebuild` (`formatting_contexts.rs:141`) -> `ReplacedContents::for_element` (`replaced.rs:183`), **strengthening damage on `HTMLImageElement` is unnecessary and would be a no-op.**

Similarly, moving `<img>` resolution to per-display-list-build (bypassing `ReplacedContents` capture) is **not** needed for correctness unless a specific box-rebuild bypass is confirmed, and would break `natural_size` / `object-fit` / intrinsic sizing (which depend on `ReplacedContents::natural_size` during fragment layout at `replaced.rs:458-519`, not display-list time).

### Step 0: 3-Minute Bisection Probe (Before Landing Any Fix)
Run these three 1-line diagnostic toggles on YouTube search results (with `FEATHER_IMGMEM=0`) to pinpoint which of Ranks 1–3 is active:
1. **Test Rank 1 (`SwapChainPartialPresent`)**: Force `buffer_age = 0` at `components/paint/paint_thread.rs:468, 511` (and disable `compositor_config` at `:413-417`).
2. **Test Rank 2 (`running_animations && built_any_display_lists`)**: Remove the early return at `components/script/event_loop/script_thread.rs:1335-1337` (or guard it with `&& !needs_rendering_update`).
3. **Test Rank 3 (`LayoutRoot::try_layout` + Lever C)**: Return `Err(())` in `LayoutRoot::try_from` (`components/layout/layout_root.rs:44`) and/or log `DisplayListBuilder::visit_image` (`components/layout/display_list/mod.rs:1046`) vs `is_box_culled` (`components/layout/display_list/paint_traversal.rs:60`).

### Minimal Correct Fixes (Corresponding to Each Confirmed Root Cause)

1. **If Rank 1 (`SwapChainPartialPresent` / Lever D) is confirmed — `components/paint/paint_thread.rs`**:
   - **Minimal fix**: In `components/paint/paint_thread.rs:413-417`, either increase `max_partial_present_rects` / disable `SwapChainPartialPresent` on Linux swap-chains where multi-slice `buffer_age` damage tracking drops stationary tile updates, **or** force `buffer_age = 0` (full present) whenever a `RenderReasons::SCENE` (new display list) transaction was published since the last frame rendered to that `surface_id`, keeping `buffer_age > 0` partial-present only for pure `APZ` / `ANIMATED_PROPERTY` / video-only frames.
   - **Why minimal & safe**: Pure scroll and video playback keep partial-present performance; scene/display-list changes (like late-decoding images) always blit cleanly without stale swap-chain pixels.

2. **If Rank 2 (`ScriptThread` render scheduling gap) is confirmed — `components/script/event_loop/script_thread.rs:1335-1337`**:
   - **Minimal fix**: Change `script_thread.rs:1335`:
     ```rust
     // Only defer to the renderer's animation tick when no document still has
     // an unbuilt display list or pending restyle from post-render microtasks/queries.
     if running_animations && built_any_display_lists && !needs_rendering_update {
         return;
     }
     ```
   - **Why minimal & safe**: If a post-render microtask or `LayoutQuery` dirtied a node or left `need_new_display_list == true` (`document.rs:3702`), the 16.67ms fallback timer is **always** armed instead of relying on a `TickAllAnimations` IPC that may have been coalesced or stopped.

3. **If Rank 3 (`LayoutRoot::try_layout` / Lever C culling) is confirmed**:
   - In `components/layout/display_list/paint_traversal.rs:60-89`: Ensure `Fragment::LayoutRoot` / `FragmentFlags::IS_REPLACED` boxes are never culled with stale/cleared `scrollable_overflow()` (if `box_fragment.border_rect()` intersects `cull_rect`, do not cull even if `scrollable_overflow` was cleared by `layout_impl.rs:1748` — note `border_rect().union(&scrollable_overflow())` already includes `border_rect()`, so check `state.origin` for `Fragment::LayoutRoot` vs `StackingContextTree` spatial origin).
   - If `LayoutRoot::try_layout` (`layout_root.rs:65-123`) fails to refresh a replaced descendant's fragment, verify `traversal.rs:391-419` invalidates every intermediate `LayoutBoxBase` between the `TryRebuild` `<img>` and the `CollectLayoutRoot` `<a id="thumbnail">`.

4. **Opportunistic hygiene fix (Rank 5 latent bug) — `components/script/dom/window/window.rs:881-898`**:
   - Instead of `std::mem::replace(&mut *self.pending_image_callbacks.borrow_mut(), images)` at `:898` (which clobbers any new callbacks registered synchronously inside `img.onload`), merge `images` back into `self.pending_image_callbacks.borrow_mut()` (or remove only `response.id` from the map while keeping other entries in place).
