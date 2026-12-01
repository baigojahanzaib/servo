# Servo Restyle Traversal Saturation Analysis (`feather-engine` / YouTube Scroll-Wave)

**Scope:** Intrinsic restyle cost inside `RecalcStyle` / `driver::traverse_dom` (`components/layout/layout_impl.rs`, `components/layout/traversal.rs`, `components/script/dom/*`, `components/script/layout_dom/*`, and `vendor/stylo/style/*`). Scheduling/fairness/coalescing levers are out of scope.

**Measured baseline (from `c247103ccff`, YouTube search scroll-wave):**
- Script thread is 87–97% inside `rendering-update(layout)`.
- In peak 10s saturation windows: `styling=1571–3064ms` vs `box-tree=135–412ms`, `fragment-layout=83–249ms`, `display-list=92–243ms` (**70–80% of all layout wall-time**).
- Note on telemetry placement: `phase_prof::STYLING` (`components/layout/layout_impl.rs:1706-1735`) wraps ONLY `RecalcStyle::pre_traverse` + `driver::traverse_dom` (it does **not** include `SnapshotSetter::new`, `prepare_stylist_for_reflow`/`stylist.flush`, `invalidation_set.process_style`, or `collect_container_sizes`/`mark_containers_for_restyle`, which run outside the guard). However, those outer functions directly determine *how many elements* and *which `RestyleKind`* (`MatchAndCascade` vs `CascadeWithReplacements` vs `CascadeOnly`) `driver::traverse_dom` executes — and therefore directly drive the 1.5–3.1s measured inside `phase_prof::STYLING`.

---

## 1. Anatomy of the Restyle Traversal: Where Cost Actually Lives

Every `restyle_and_build_trees` call (`components/layout/layout_impl.rs:1620-1873`) executes four sub-phases that feed or run inside `phase_prof::STYLING`:

| Sub-phase | Location in Tree | What Runs Per Mutation Batch | Worst-Case Path Hit by Servo's Mutation Pattern |
|---|---|---|---|
| **A. Pre-traversal setup & stylesheet flush** | `layout_impl.rs:1628-1668`, `layout_impl.rs:1546-1617` | `SnapshotSetter::new` drains `pending_restyles` and stamps `HAS_SNAPSHOT` + `data.hint` + `data.damage`; `prepare_stylist_for_reflow` flushes document & shadow stylesheets; `invalidation_set.process_style` walks from `<html>`. | **Catastrophic false-positive full invalidation:** `flush_stylesheets_for_reflow()` (`document.rs:5237-5248`) returns `true` for *any* `<style>` addition/removal, causing `layout_impl.rs:1588-1591` to call `stylist.force_stylesheet_origins_dirty(Origin::Author.into())` → `StylesheetInvalidationSet::invalidate_fully()` (`stylesheet_set.rs:587`) → `RestyleHint::restyle_subtree()` on `<html>` (`invalidation/stylesheets.rs:267-274`). Every lazy-loaded Polymer `<style>` triggers a 100% full-DOM `MatchAndCascade`. |
| **B. Element invalidation (snapshots & selector deps)** | `vendor/stylo/style/traversal.rs:134-154` (`pre_traverse`), `vendor/stylo/style/traversal.rs:701-706` (`note_children`), `vendor/stylo/style/data.rs:459-499`, `vendor/stylo/style/invalidation/element/state_and_attributes.rs:261-423`, `vendor/stylo/style/invalidation/element/invalidator.rs:943-1089` | For each element with `HAS_SNAPSHOT`, `TreeStyleInvalidator` diffs old vs new classes/IDs/attrs/state against `InvalidationMap` and walks descendants/siblings matching compound selectors. | **Two severe amplifiers:** (1) `StateAndAttrInvalidationProcessor::collect_invalidations` (`state_and_attributes.rs:414-416`) aborts fine-grained invalidation and promotes to `RestyleHint::RESTYLE_DESCENDANTS` (full subtree `MatchAndCascade`) whenever `dom_descendants.len() > 150` — easily tripped on YouTube's massive stylesheet for broad class/attr churn on containers. (2) `element_attr_will_change` (`document.rs:5321-5385`) creates a full attribute snapshot even for `style` attribute mutations (`other_attributes_changed = true`), unstyled/display:none elements, and attributes not referenced by any CSS selector. |
| **C. Rule matching (`MatchAndCascade` + `StyleSharingCache`)** | `traversal.rs:501-556`, `style_resolver.rs:500-616`, `rule_collector.rs:147-250`, `selector_map.rs:255-390`, `sharing/mod.rs:703-909` | For `MatchAndCascade`: updates `StyleBloom`, tries `StyleSharingCache` (32 entries/depth, `sharing/mod.rs:96`), and on miss runs `Stylist::push_applicable_declarations` across UA + Author + Shadow `SelectorMap` buckets (id/class/attr/local_name/state/other), sorts rules, evaluates `@container` & `@scope`, interns rule node, then repeats for eager pseudos (`::before`/`::after`). | **Dominates wall-time on Servo:** (1) Servo **never** uses `TraversalFlags::AnimationOnly` or `RestyleHint::RESTYLE_CSS_ANIMATIONS` (`CascadeWithReplacements`); animating elements get `RESTYLE_SELF` → full `MatchAndCascade` every tick (`animation_manager.rs:191` → `element.rs:412`). (2) Every `traverse_dom` constructs a brand-new `ScopedTLS<ThreadLocalStyleContext>` (`driver.rs:119`, `scoped_tls.rs:33-39`, `context.rs:676-690`), throwing away `StyleSharingCache`, `RuleCache`, `StyleBloom`, and `SelectorCaches` on every small mutation batch — destroying cross-batch cache warmth and paying setup/teardown overhead on every reflow. (3) Style sharing misses on any element with `has_animations` (`sharing/mod.rs:842-847`) or different shadow root `CascadeData` pointers (`sharing/mod.rs:806-822`). |
| **D. Cascade, animation post-processing & damage diff** | `traversal.rs:557-615`, `style_resolver.rs:251-456`, `properties/cascade.rs:280-450`, `matching.rs:543-837`, `matching.rs:1049-1225` | `cascade_style_and_visited` resolves custom properties, prioritary properties, `RuleCache` reset-struct reuse (`cascade.rs:384`), non-prioritary properties, and `StyleAdjuster`. Then `finish_restyle` runs `process_animations` (`matching.rs:543-837`) and `accumulate_damage_for` (`matching.rs:840-918`). | **Lock contention & double-cascade in Servo's `matching.rs`:** Inside `#[cfg(feature = "servo")] process_animations_for_style` (`matching.rs:735-744`), **every single styled element** (primary + `::before` + `::after`) acquires `context.shared.animations.sets.read()` (`parking_lot::RwLock`) and does a `FxHashMap::get` to check `script_inputs`, even when `!self.may_have_animations()` and zero WAAPI animations exist. Across parallel Rayon threads, this bounces the `RwLock` cache line on every element styled. Furthermore, `ComputedValues` diffing + custom-property inheritance propagates `RECASCADE_SELF` down subtrees whenever a custom property changes on a high ancestor (`matching.rs:892-900`, `913-915`). |

### Why Servo's Usage Pattern Hits Worst-Case Paths (Qualitative Breakdown)

On a mutation-heavy scroll wave (many small mutation batches per second + active animations + lazy DOM appends + Polymer `<style>`/shadow-root updates), the cost inside `phase_prof::STYLING` breaks down structurally as:

1. **Unnecessary `MatchAndCascade` volume (estimated 50–70% of styling cost):** Elements that should either not be traversed at all, or should take `CascadeWithReplacements` / `CascadeOnly`, are promoted to full `MatchAndCascade`:
   - Animation ticks (`RESTYLE_SELF` instead of `RESTYLE_CSS_ANIMATIONS`, *plus* finished `fill-mode: forwards/both` animations re-dirtied forever).
   - Stylesheet additions/removals (`force_stylesheet_origins_dirty` nuking incremental `StylesheetInvalidationSet` into `restyle_subtree()` on `<html>`).
   - Parent `RESTYLE_SELF` on every `appendChild`/`removeChild`/text mutation (`document.rs:1486` → `element.rs:412`).
   - Container-query convergence using `RestyleHint::restyle_subtree()` (`layout_impl.rs:1256`) rather than size-container-dependent filtering.
   - `HAS_DIRTY_DESCENDANTS` stamped on the dirty element *itself* (`document.rs:1033,1052`), forcing `note_children` to lock and inspect all direct children of mutated containers.
2. **Per-element rule matching + cascade cost on genuinely newly-inserted/changed elements (estimated 20–35% of styling cost):**
   - Cold `StyleSharingCache` / `RuleCache` / `StyleBloom` destroyed at the end of every `traverse_dom` (`driver.rs:119`).
   - Under-provisioned / misaligned Rayon pool (`layout_threads: 3` hardcoded in `components/config/prefs.rs:688` + `.use_current_thread()` mismatch in `driver.rs:65-69` and `global_style_data.rs:204`).
   - Per-element global `RwLock::read()` contention in `process_animations_for_style` (`matching.rs:735-744`) and `has_animations` (`servo_dangerous_style_element.rs:366-391`).
3. **Tree invalidation & traversal overhead (estimated 10–20% of styling cost):**
   - `TreeStyleInvalidator` walking large subtrees on broad YouTube descendant selectors or hitting the 150-dependency cutoff (`state_and_attributes.rs:414`).
   - Obsolete `if cfg!(feature = "servo") && !data.damage.is_empty()` (`traversal.rs:212`) forcing style traversal onto elements that only have layout damage.
   - `apply_selector_flags` bug (`servo_dangerous_style_element.rs:999-1013`) smearing parent/self selector flags onto the wrong element, over-triggering `HAS_SLOW_SELECTOR` in `Element::children_changed` (`element.rs:5814-5833`).

---

## 2. YouTube-Specific Amplifier Audit

### (a) Container Queries — Post-#231 Residual Cost & Traversal Bug
Commit `a05ed9a5b64` (#231) replaced root-element `restyle_subtree()` with per-container diffing (`layout_impl.rs:1444-1481`), but **three structural costs remain**:

1. **Unconditional O(|DOM|) walk on *every* reflow (`layout_impl.rs:1212-1242`, `1428-1431`):** Once `self.has_size_containers` latches `true` (`layout_impl.rs:1729-1734`), every single reflow runs `Self::collect_container_sizes(root_element.as_node(), &mut container_sizes)` recursively over the entire flat tree (even for a 1-node opacity/text mutation), followed by an O(|DOM| × |changed|) `mark_containers_for_restyle` walk (`layout_impl.rs:1247-1263`, linear `targets.contains(&node.opaque())`) whenever any lazy-loaded item containing a size container appears.
2. **Full `restyle_subtree()` on changed containers (`layout_impl.rs:1256`):** `mark_containers_for_restyle` inserts `RestyleHint::restyle_subtree()`, forcing full `MatchAndCascade` on **every descendant** of the resized/newly-inserted container — even descendants that never evaluated a `@container` size query or used `cq*` units. Stylo already tracks `ComputedValueFlags::USES_CONTAINER_UNITS` (`computed_value_flags.rs:102`) and `DEPENDS_ON_CONTAINER_STYLE_QUERY` (`computed_value_flags.rs:120`), and passes `&mut context.extra_data.cascade_input_flags` into `ContainerCondition::matches` (`stylist.rs:3798-3804`), so tracking `DEPENDS_ON_SIZE_CONTAINER_QUERY` is a tiny, natural extension that avoids restyling non-querying descendants.
3. **Broken `dirty_descendants` / `dirty_root` plumbing on iteration ≥ 1 (`layout_impl.rs:1247-1263`, `1472-1480`):**
   - On iteration 0, `compute_damage_and_rebuild_box_tree_below_dirty_root` clears `HAS_DIRTY_DESCENDANTS` on every visited element (`components/layout/traversal.rs:221`).
   - `mark_containers_for_restyle` sets `data.hint.insert(RestyleHint::restyle_subtree())` on target containers, **without** setting `HAS_DIRTY_DESCENDANTS` along their ancestor chains and **without** updating `reflow_request.restyle.dirty_root`.
   - When `original_dirty_root` is an ancestor of a changed container (not the container itself), `RecalcStyle::pre_traverse(original_dirty_root, shared)` (`layout_impl.rs:1720`) checks `element_needs_traversal` (`vendor/stylo/style/traversal.rs:169-218`): `original_dirty_root` has no `dirty_descendants`, empty `hint`, and empty `damage`, so `pre_traverse` returns `should_traverse() == false` and bails out without restyling the container! Conversely, when the changed container *is* `original_dirty_root` (e.g., a top-level shell container when `dirty_root` fell back to root), it restyles the entire subtree unconditionally.

### (b) Huge Stylesheets, Broad Selectors & Stylesheet Invalidation False Positives
YouTube ships massive Polymer/Web-Component stylesheets with thousands of descendant combinators (e.g. `ytd-app[is-watch-page] ...`, `[dark] ...`, `.style-scope.ytd-video-renderer ...`) and dynamically injects `<style>` elements / shadow-root styles as new custom elements upgrade during scroll:

1. **Document stylesheet add/remove destroys incremental invalidation (`document.rs:5237-5248`, `window.rs:2926-2932`, `layout_impl.rs:1588-1595`):**
   - `Document::add_owned_stylesheet` (`document.rs:5526`) and `remove_stylesheet` (`document.rs:5581`) already call `LayoutThread::add_stylesheet` / `remove_stylesheet` (`layout_impl.rs:333-356`), which call `self.stylist.append_stylesheet` / `insert_stylesheet_before` / `remove_stylesheet`. Stylo's `DocumentStylesheetSet` records fine-grained per-selector invalidations in `StylesheetInvalidationSet` (`invalidation/stylesheets.rs:134-185`).
   - Yet `Document::flush_stylesheets_for_reflow()` (`document.rs:5237-5248`, carrying an explicit `FIXME(emilio)`) cannot distinguish a plain stylesheet add/remove from a CSSOM rule mutation, so it returns `stylesheets_changed = true`.
   - `Window::reflow` (`window.rs:2930`) drops `dirty_root` and falls back to `<html>`.
   - `LayoutThread::prepare_stylist_for_reflow` (`layout_impl.rs:1588-1591`) then calls `self.stylist.force_stylesheet_origins_dirty(Origin::Author.into())`, which calls `self.invalidations.invalidate_fully()` (`stylesheet_set.rs:587`) and marks the entire Author `SheetCollection` as `DataValidity::FullyInvalid` (`stylesheet_set.rs:592`).
   - Result: on **every** dynamically inserted `<style>` or constructed stylesheet, Servo (i) discards the incremental `StylesheetInvalidationSet`, (ii) rebuilds the **entire** Author `CascadeData` (re-indexing all rules of every YouTube stylesheet), (iii) rebuilds the font-face set (`layout_impl.rs:1598-1608`), (iv) sets `TraversalFlags::ForCSSRuleChanges` (`layout_impl.rs:1681-1684`) forcing `needs_animations_update` on all animating nodes (`matching.rs:273-287`), and (v) stamps `RestyleHint::restyle_subtree()` on `<html>` (`invalidation/stylesheets.rs:272`), triggering a **full-document `MatchAndCascade`**.
2. **ShadowRoot stylesheet invalidation (`shadowroot.rs:269-279`):** Always calls `author_styles.stylesheets.force_dirty()` and stamps `RestyleHint::restyle_subtree()` on the shadow host.
3. **Invalidation-map 150-dependency cliff (`state_and_attributes.rs:414-416`):** Any class/attribute change on a high-level Polymer container whose changed class/attr appears on the left side of >150 descendant selectors triggers `self.data.hint.insert(RestyleHint::RESTYLE_DESCENDANTS)`, bypassing `TreeStyleInvalidator` and full-restyling the entire subtree.
4. **Broad selector flags bug (`servo_dangerous_style_element.rs:999-1013`):** `apply_selector_flags` checks `self_flags = flags.for_self()` and `parent_flags = flags.for_parent()`, then erroneously inserts the **unmasked** `flags` into both `self.element` (line 1003) and `p.element` (line 1011). Parent-only flags like `HAS_SLOW_SELECTOR` / `HAS_SLOW_SELECTOR_LATER_SIBLINGS` / `HAS_EDGE_CHILD_SELECTOR` leak onto child elements whenever combined with a self flag, causing `Element::children_changed` (`element.rs:5814-5833`) to over-dirty with `NodeDamage::Other` (`RESTYLE_SELF` + `RestyleDamage::reconstruct()`).

### (c) Animation-Driven Restyles (CSS Animations, Transitions & WAAPI)
YouTube search results continuously run shimmer skeletons, loading spinners, ripple/opacity transitions, and WAAPI animations during scroll. Servo's animation styling path has **three compounding architectural defects**:

1. **Zero `AnimationOnly` / `CascadeWithReplacements` fast path (`animation_manager.rs:174-195`, `element.rs:406-415`, `layout_impl.rs:1681-1684`):**
   - Every animation tick calls `AnimationManager::mark_animating_nodes_as_dirty` (`animation_manager.rs:174-195`) → `node.dirty(no_gc, NodeDamage::Style)` → `Element::restyle` (`element.rs:412`) → **`restyle.hint.insert(RestyleHint::RESTYLE_SELF)`**.
   - In Stylo (`data.rs:412-415`, `traversal.rs:501-570`), `RESTYLE_SELF` forces `RestyleKind::MatchAndCascade` — re-running **full CSS selector matching across all stylesheets** for every animating element on every frame!
   - By contrast, Stylo already implements the full Gecko fast path: `RestyleHint::RESTYLE_CSS_ANIMATIONS` / `RESTYLE_CSS_TRANSITIONS` + `TraversalFlags::AnimationOnly` → `RestyleKind::CascadeWithReplacements` (`traversal.rs:557-570`, `matching.rs:150-189`), which swaps only the `CascadeOrigin::Animations`/`Transitions` rule node in the `RuleTree` and recascades **with zero selector matching**. Servo never sets `RESTYLE_CSS_ANIMATIONS`, `RESTYLE_CSS_TRANSITIONS`, or `TraversalFlags::AnimationOnly` anywhere in `components/`.
2. **Finished `fill-mode: forwards` / `both` and paused animations are re-dirtied on every tick forever (`animation_manager.rs:185-192`, `matching.rs:815-821`):**
   - `matching.rs:815-821` retains finished animations with `AnimationFillMode::Forwards | AnimationFillMode::Both` in `DocumentAnimationSet::sets` so their end values continue applying.
   - `AnimationManager::mark_animating_nodes_as_dirty` (`animation_manager.rs:187-192`) iterates `sets.keys()` **without filtering by `set.needs_animation_ticks()`** (unlike `do_post_reflow_update` at line 305, which *does* check `state.needs_animation_ticks()`!).
   - Every finished shimmer/fade-in/WAAPI animation with `fill: forwards` or paused state stays in `sets` and gets dirtied with `RESTYLE_SELF` on **every timeline advance** as long as any other animation exists (or whenever `update_animations_and_send_events` runs at `document.rs:5704-5720`).
3. **Unconditional `RwLock::read()` + hash lookup on every styled element (`matching.rs:735-744`):**
   - Added in #220 for WAAPI `script_inputs`, `process_animations_for_style` unconditionally executes `context.shared.animations.sets.read().get(&key)` on **every** styled element (and its `::before` and `::after` pseudos at `matching.rs:602-613`, `642-647`), *before* the `!self.may_have_animations()` early-return guard at line 748!
   - On a parallel Rayon restyle across worker threads, every single element styled contends on the single `parking_lot::RwLock` cache line of `DocumentAnimationSet::sets` (atomic fetch_add/fetch_sub per read lock acquire/release) and probes `FxHashMap` — even when zero script animations are pending in the entire document. Setting `NodeFlags::HAS_EVER_ANIMATED` (or a single `AtomicBool` `has_pending_script_inputs` on `DocumentAnimationSet`) when enqueuing a `ScriptAnimationInput` eliminates 100% of this overhead for non-animating elements.

### (d) Snapshot, Dirty-Bit & Subtree Re-Walk Amplifiers
1. **`HAS_DIRTY_DESCENDANTS` stamped on the dirty element itself (`document.rs:1032-1060`, `document.rs:5620-5636`):**
   - `Document::note_dirty_element` uses `inclusive_ancestors_in_flat_tree_unrooted` (`document.rs:1039-1052`) and sets `NodeFlags::HAS_DIRTY_DESCENDANTS` on `element` itself (and line 1033 does so when setting the initial `dirty_root`).
   - `drain_pending_restyles` (`document.rs:5632`) calls `element.note_dirty_descendants(no_gc)` for every entry in `pending_restyles` (including single-leaf attribute/class/animation mutations).
   - Consequently, in `recalc_style_at` (`vendor/stylo/style/traversal.rs:430-457`), `element.has_dirty_descendants()` is **always true** on every mutated element, forcing `note_children` (`traversal.rs:664-730`) to iterate all direct children, call `child.mutate_data()`, and check `element_needs_traversal` — and forcing `compute_damage_and_rebuild_box_tree_below_dirty_root` (`components/layout/traversal.rs:324-337`) to walk all children as well. On a YouTube container like `<div id="contents">` with 100+ video card children, any attribute/class change on the container scans every card child in both style and box-tree traversals even when zero children are affected.
2. **Unconditional `RESTYLE_SELF` on parent for every DOM child mutation (`document.rs:1477-1487`, `element.rs:406-421`):**
   - Every child insertion/removal calls `content_and_heritage_changed` → `parent.dirty(NodeDamage::ContentOrHeritage)` → `Element::restyle` → `RestyleHint::RESTYLE_SELF` (`element.rs:412`, carrying `FIXME(bholley)`).
   - Appending lazy-loaded YouTube items into a feed list forces full `MatchAndCascade` on the parent container every time, even when the parent has no `:empty` or `:has()` selector dependency.
3. **Eager full-attribute snapshot allocation on every attribute write (`document.rs:5321-5385`):**
   - `element_attr_will_change` does not check `el.is_styled()` or ancestor `display: none`; it inserts into `pending_restyles` (making `restyle_reason.needs_restyle()` return `true` even if all mutations are inside `display: none` or unstyled subtrees), clones **every attribute** of the element into `snapshot.attrs` (`document.rs:5377-5383`), and marks `other_attributes_changed = true` even for `style` attribute mutations (`document.rs:5338-5340, 5370`) — triggering full `TreeStyleInvalidator` runs for inline `style="..."` updates that could be pure `CascadeWithReplacements(RESTYLE_STYLE_ATTRIBUTE)` when no `[style]` selector exists in the stylesheet.
4. **Obsolete `cfg!(feature = "servo") && !data.damage.is_empty()` traversal gate (`vendor/stylo/style/traversal.rs:209-214`):**
   - A leftover from legacy Layout 2013 (which did flow construction in `process_postorder`). Layout 2020 sets `needs_postorder_traversal() -> false` (`components/layout/traversal.rs:85-87`) and runs box-tree damage separately after styling, yet `element_needs_traversal` still forces style traversal to visit elements solely because they carry layout damage.
5. **Unconditional `dir=auto` ancestor + flat-tree double walk on every `children_changed` (`element.rs:5776-5812`):**
   - Not inside `phase_prof::STYLING` itself, but fires during DOM appends on script thread and can call `node.dirty(NodeDamage::Other)` up both DOM and flat-tree ancestor chains.

---

## 3. Complete Design Space for Intrinsic Restyle Cost Reduction (Ranked by Impact × Feasibility)

All items below reduce intrinsic work inside `RecalcStyle` / `driver::traverse_dom` (no scheduling/coalescing).

| Rank | Lever | Impact | Feasibility | Why It Matters on YouTube Scroll-Wave |
|---|---|---|---|---|
| **1** | **Animation `CascadeWithReplacements` fast path + `needs_animation_ticks()` filter + remove redundant `sets.read()`** | **Very High** | **High** (1–2 days, localized) | Eliminates full `MatchAndCascade` selector matching on every animation tick (shimmers, spinners, transitions, WAAPI), stops re-dirtying finished `fill-mode: forwards/both` animations forever, and removes a global `RwLock::read()` + `FxHashMap` probe from *every single styled element* across all Rayon threads. |
| **2** | **Preserve incremental `StylesheetInvalidationSet` on stylesheet add/remove** | **Very High** | **High** (1 day, surgical) | Eliminates full Author `CascadeData` rebuild + `RestyleHint::restyle_subtree()` on `<html>` + `rebuild_font_face_set` + `TraversalFlags::ForCSSRuleChanges` whenever YouTube/Polymer inserts or removes a `<style>` element or constructed stylesheet during scroll. |
| **3** | **DOM dirty-bit & selector-flag narrowing bundle** (`apply_selector_flags` mask bug, `HAS_DIRTY_DESCENDANTS` off self, `content_and_heritage_changed` parent `RESTYLE_SELF`, obsolete `data.damage` traversal gate, `element_attr_will_change` fast-skip) | **High** | **High** (1–2 days, low risk) | Stops scanning 100+ video-card children on every container mutation, stops parent `MatchAndCascade` on every `appendChild`/`removeChild`, fixes leaked `HAS_SLOW_SELECTOR` flags causing `NodeDamage::Other`, and skips full attribute snapshots for unstyled/`display:none`/inline-`style`-only mutations. |
| **4** | **Container-query targeted restyle (`DEPENDS_ON_SIZE_CONTAINER_QUERY`) + incremental container tracking + fix iteration ≥ 1 `dirty_descendants`** | **High** | **High** (1–2 days) | Replaces `RestyleHint::restyle_subtree()` on changed containers with a conditional hint (only rematches descendants that actually evaluated a `@container` size query or `cq*` unit), fixes the missing `dirty_descendants`/`dirty_root` bug on convergence iteration ≥ 1, and removes the unconditional O(\|DOM\|) `collect_container_sizes` walk on every reflow. |
| **5** | **Rayon pool sizing & `.use_current_thread()` fix (`layout_threads: 3` → core-scaled up to `STYLO_MAX_THREADS = 6`, work-unit tuning)** | **Medium–High** | **High** (hours) | `components/config/prefs.rs:688` hardcodes `layout_threads: 3` (leaving half the cores idle vs Gecko's `num_cpus * 3 / 4` up to 6 at `global_style_data.rs:192,196`). Worse, `global_style_data.rs:204` uses `.use_current_thread()`, so if `STYLE_THREAD_POOL` is lazily initialized on a thread other than the layout caller (e.g. `stylesheet_loader.rs:584`), `driver.rs:65-69` sees `pool.current_thread_index().is_none()`, spawns onto a worker, and parks the layout thread — leaving only 2 active threads! Fixing thread-pool construction (or removing `.use_current_thread()` in Servo) + raising `layout_threads` to `-1` (auto) immediately doubles parallel throughput on 6+ core machines. |
| **6** | **Reuse `ThreadLocalStyleContext` across traversals (or persist `RuleCache` across reflows)** | **Medium** | **Medium** (2–3 days) | `driver.rs:119` creates a fresh `ScopedTLS<ThreadLocalStyleContext>` per `traverse_dom`, destroying `StyleSharingCache`, `RuleCache`, `StyleBloom`, and `SelectorCaches` every reflow. On Servo's pattern of many small mutation batches/sec, `RuleCache` (cached reset structs per `StrongRuleNode`, `rule_cache.rs:124`) starts cold every batch. Persisting a generation-stamped `RuleCache` (invalidated on `stylist.num_rebuilds` or device change) on `LayoutThread` (or pooled per worker) avoids repeated reset-struct cascades across sequential batches. |
| **7** | **ShadowRoot incremental stylesheet invalidation + shared `CascadeData` for identical constructed/Polymer sheets** | **Medium** | **Medium** (2–4 days) | `ShadowRoot::invalidate_stylesheets` (`shadowroot.rs:269-279`) always calls `force_dirty()` + `restyle_subtree()`. Also `StyleSharingCache` (`sharing/mod.rs:806-822`) checks `shadow_root_style_data_equals` by `CascadeData` pointer identity; Gecko's `AuthorDataCache` (`stylist.rs:2102`) shares `CascadeData` across shadow roots with identical stylesheets so cousin elements across shadow roots can hit the style-sharing cache. |
| **8** | **Upstream Gecko/Stylo parity: fine-grained CSSOM rule invalidation & `viewport_unit_usage` / font-load scoping** | **Low–Medium** (spiky) | **Medium** | `document.dirty_all_nodes` is called on viewport resize (`window.rs:2920-2924`, despite Stylo already exposing `ElementStyles::viewport_unit_usage()` at `data.rs:194-224`!) and on every web-font load (`script_thread.rs:3639`, `fontfaceset.rs:141`, `window.rs:4138`). CSSOM `insertRule`/`deleteRule` calls `invalidate_stylesheets` instead of `StylesheetInvalidationSet::collect_invalidations_for_rule`. |
| **9** | **Offscreen subtree restyle skipping (`content-visibility: auto` / viewport-culled lazy styling)** | **High on long feeds (if page uses `content-visibility` or heuristics)** | **Low** (high risk if speculative) | **Spec-safe path:** Implement CSS `content-visibility: auto` (skipping style/layout for skipped subtrees via `IntersectionObserver` proximity, resolving on demand for `getComputedStyle`/DOM queries via `style::traversal::resolve_style` at `vendor/stylo/style/traversal.rs:228-334`). **Speculative offscreen skipping** without `content-visibility` is hazardous: YouTube JS calls `getBoundingClientRect` / `offsetHeight` / `getComputedStyle` on offscreen cards, and skipping styles breaks inherited counters, `:nth-*`, container queries, and box-tree integrity unless backed by an on-demand `ensure_styled_up_to(node)` barrier. Worth implementing `content-visibility: auto` properly, **not** ad-hoc offscreen restyle skipping. |

### Telemetry Prerequisite (Recommended 30-Min Companion Instrumentation)
Before/alongside landing Fixes 1–3, expose Stylo's existing `PerThreadTraversalStatistics` (`elements_traversed`, `elements_styled`, `elements_matched`, `styles_shared`, `styles_reused`, already accumulated in `driver.rs:149-169` and `traversal.rs:353,492,527,531`!) under `SERVO_SCRIPTPROF` in `vendor/stylo/style/driver.rs:19-32` + `layout_impl.rs`. That immediately gives exact empirical ratios of `traversed : styled : matched : shared : reused` and `stylesheets_changed` / `container_iterations` per 10s window on live YouTube scroll waves.

---

## 4. Top 3 Concrete Implementation Sketches (Verified File & Line References)

### Fix #1: Animation Fast Path (`CascadeWithReplacements`) + `needs_animation_ticks()` Filter + Remove Per-Element `sets.read()`

**Problem summary (3 compounding bugs):**
1. `vendor/stylo/style/matching.rs:735-744` acquires `context.shared.animations.sets.read()` + `FxHashMap::get` on *every* styled element (primary + `::before` + `::after`), even though `components/script/dom/document/animation_manager.rs:1071` already sets `NodeFlags::HAS_EVER_ANIMATED` (`self.may_have_animations() == true`) when enqueueing `script_inputs`.
2. `components/script/dom/document/animation_manager.rs:185-193` dirties *every* key in `sets` without checking `set.needs_animation_ticks()`, permanently re-styling finished `fill-mode: forwards/both` and paused animations every tick.
3. `animation_manager.rs:191` calls `node.dirty(no_gc, NodeDamage::Style)` → `Element::restyle` (`components/script/dom/element/element.rs:412`) → `RestyleHint::RESTYLE_SELF`, forcing full `MatchAndCascade` selector matching instead of `CascadeWithReplacements` using the already-implemented `ServoDangerousStyleElement::animation_rule` (`servo_dangerous_style_element.rs:178-189`) and `transition_rule` (`servo_dangerous_style_element.rs:191-202`).

**Exact implementation sketch:**

1. **Remove unconditional `RwLock::read()` in `vendor/stylo/style/matching.rs:731-752`:**
   Because `animation_manager.rs:1071` already sets `NodeFlags::HAS_EVER_ANIMATED` before any restyle runs for script inputs, `self.may_have_animations()` is already `true` for any element with pending `script_inputs`. Delete the `has_pending_script_inputs` lock+lookup block at `matching.rs:735-744`:
   ```rust
   // vendor/stylo/style/matching.rs:731-752
   if !needs_animations_update &&
       !might_need_transitions_update &&
       !self.may_have_animations()
   {
       return false;
   }
   ```
   *(Zero lock acquisitions for every non-animating element in the document; `animation_set.script_inputs` is still checked right below at `matching.rs:771` whenever `self.may_have_animations()` is true.)*

2. **Filter active animations and emit replacement hints in `components/script/dom/document/animation_manager.rs:174-195`:**
   ```rust
   // components/script/dom/document/animation_manager.rs:185-194
   let sets = self.sets.sets.read();
   let rooted_nodes = self.rooted_animation_nodes.borrow();
   let mut dirtied_any = false;
   for (key, set) in sets.iter() {
       if !set.needs_animation_ticks() {
           continue;
       }
       let Some(node) = rooted_nodes.get(&NoTrace(key.node)) else {
           continue;
       };
       let Some(element) = node.downcast::<Element>() else {
           continue;
       };
       // Initial WAAPI compilation or pseudo-element animations fall back to
       // RESTYLE_SELF; steady-state element animations/transitions use
       // rule-node replacement (skipping selector matching completely).
       if !set.script_inputs.is_empty() || key.pseudo_element.is_some() {
           node.dirty(no_gc, NodeDamage::Style);
       } else {
           let mut hint = RestyleHint::empty();
           if set.animations.iter().any(|a| a.state.needs_to_be_ticked()) {
               hint.insert(RestyleHint::RESTYLE_CSS_ANIMATIONS);
           }
           if set.transitions.iter().any(|t| t.state.needs_to_be_ticked()) {
               hint.insert(RestyleHint::RESTYLE_CSS_TRANSITIONS);
           }
           if !hint.is_empty() {
               element.restyle_with_hint(no_gc, hint); // inserts hint into pending_restyles + note_dirty_element
           }
       }
       dirtied_any = true;
   }
   dirtied_any
   ```
   *(Add helper `Element::restyle_with_hint` next to `Element::restyle` at `components/script/dom/element/element.rs:406-427` that inserts `hint` without `RESTYLE_SELF`.)*

3. **Allow Servo's single-pass normal traversal to apply animation rule replacements in `vendor/stylo/style/`:**
   - `vendor/stylo/style/data.rs:571-579`: gate the `debug_assert!(!hint.has_animation_hint(), ...)` on `#[cfg(feature = "gecko")]`. `restyle_kind()` will then return `Some(RestyleKind::CascadeWithReplacements(hint & RestyleHint::replacements()))` when `RESTYLE_SELF` is absent.
   - `vendor/stylo/style/matching.rs:123-189` (`PrivateMatchMethods::replace_rules_internal`): move the `RESTYLE_CSS_TRANSITIONS` and `RESTYLE_CSS_ANIMATIONS` replacement blocks (lines 163–185) so that on `#[cfg(feature = "servo")]` they execute even when `!context.shared.traversal_flags.for_animation_only()` (alongside `RESTYLE_STYLE_ATTRIBUTE` at lines 125–141).
   - `vendor/stylo/style/traversal.rs:409-413` and `vendor/stylo/style/invalidation/element/restyle_hints.rs:117-121`: gate the `debug_assert!(!data.hint.has_animation_hint())` assertions on `#[cfg(feature = "gecko")]`. (`RestyleHint::propagate_for_non_animation_restyle` at `restyle_hints.rs:128-156` already drops `RESTYLE_CSS_ANIMATIONS` / `RESTYLE_CSS_TRANSITIONS` after consuming them, so children only receive `RECASCADE_SELF` from `accumulate_damage_for` if an inherited animated property actually changed.)
   - **Correctness check:** `compute_style` (`traversal.rs:557-570`) calls `element.replace_rules(...)` → `cascade_styles_with_default_parents` → `element.finish_restyle(...)` → `process_animations(...)`. Because `replace_single_rule_node` already installed the updated `CascadeOrigin::Animations` / `Transitions` declaration block from `self.animation_rule` / `self.transition_rule`, `process_animations` sees the updated style, cleans up finished animations, and computes exact `RestyleDamage` — **with zero selector matching**.

---

### Fix #2: Preserve Incremental `StylesheetInvalidationSet` on Stylesheet Add/Remove

**Problem summary:**
Adding or removing a `<style>` or constructed stylesheet already feeds the exact sheet into `self.stylist.append_stylesheet` / `insert_stylesheet_before` / `remove_stylesheet` (`components/layout/layout_impl.rs:333-356`), building a precise `StylesheetInvalidationSet` in Stylo. Yet `Document::flush_stylesheets_for_reflow()` (`components/script/dom/document/document.rs:5237-5248`) collapses that into a single `bool` (`stylesheets_changed`), causing `prepare_stylist_for_reflow` (`components/layout/layout_impl.rs:1588-1591`) to call `self.stylist.force_stylesheet_origins_dirty(Origin::Author.into())` → `StylesheetInvalidationSet::invalidate_fully()` (`vendor/stylo/style/stylesheet_set.rs:587`) → full Author `CascadeData` rebuild + full-document `RestyleHint::restyle_subtree()` on `<html>` (`vendor/stylo/style/invalidation/stylesheets.rs:267-274`).

**Exact implementation sketch:**

1. **Distinguish incremental sheet add/remove from opaque CSSOM rule mutation in `Document` (`components/script/dom/document/document.rs`):**
   - Add a `Cell<bool>` field `stylesheets_force_invalidated` (default `false`) on `Document` (near `stylesheets` / `shadow_roots_styles_changed`).
   - In `Document::invalidate_stylesheets` (`document.rs:2183-2192`) — which is called for CSSOM rule edits (`cssstylesheet.rs:295`), `<style media>` mutations (`htmlstyleelement.rs:407`), and `<link>` reloads (`htmllinkelement.rs:175,441,779`) — set `self.stylesheets_force_invalidated.set(true)`.
   - Do **not** set `stylesheets_force_invalidated` in `add_owned_stylesheet` (`document.rs:5499-5540`), `append_constructed_stylesheet` (`document.rs:5546-5563`), or `remove_stylesheet` (`document.rs:5577-5589`), because all three already mirror the exact sheet into `self.window.layout_mut().add_stylesheet` / `remove_stylesheet` (`layout_impl.rs:333-356`).
   - Change `flush_stylesheets_for_reflow` (`document.rs:5237-5248`) to return a two-bit enum or struct (e.g., `StylesheetChangeKind { None, Incremental, ForceInvalidated }`) and reset `self.stylesheets_force_invalidated.set(false)`.

2. **Avoid `force_stylesheet_origins_dirty` on incremental changes in `components/layout/layout_impl.rs:1588-1612`:**
   ```rust
   // components/layout/layout_impl.rs:1588-1595
   if reflow_request.stylesheets_force_invalidated() {
       self.stylist
           .force_stylesheet_origins_dirty(Origin::Author.into());
   }

   document.flush_shadow_root_stylesheets_if_necessary(&mut self.stylist, guards.author);

   let invalidation_set = self.stylist.flush(guards);
   ```
   - `self.stylist.flush(guards)` (`vendor/stylo/style/stylist.rs:1094-1120`) sees `self.stylesheets.has_changed() == true` (set by `append_stylesheet` / `remove_stylesheet`), incrementally updates `CascadeData` for only the added/removed sheet, and returns the fine-grained `StylesheetInvalidationSet` (bucketed by class/ID/local-name from the new sheet's rules).
   - `invalidation_set.process_style(dangerous_root_element, Some(&snapshot_map))` (`layout_impl.rs:1665-1667` → `vendor/stylo/style/invalidation/stylesheets.rs:252-363`) then marks **only** elements matching selectors from the newly added/removed sheet and already sets `element.set_dirty_descendants()` along the ancestor chain at `vendor/stylo/style/invalidation/stylesheets.rs:354-360`.
   - Also: gate `self.font_context.rebuild_font_face_set(...)` (`layout_impl.rs:1597-1611`) so it skips when no `@font-face` rules were present in the added/removed sheet (or check `invalidation_set.cascade_data_difference` / sheet contents), avoiding spurious `dirty_all_nodes` cascades (`window.rs:4133-4139`).

3. **Keep `dirty_root` scoped when `invalidation_set` is non-empty:**
   - In `components/script/dom/window/window.rs:2928-2932`, `dirty_root` still falls back to `GetDocumentElement()` when `stylesheets_changed` is true so `pre_traverse` starts at the root and sees all elements invalidated by `invalidation_set.process_style`, **but** because `invalidation_set.process_style` only sets `dirty_descendants` along paths to actually-invalidated elements (not `restyle_subtree()` on `<html>`), `driver::traverse_dom` skips all untouched subtrees instead of restyling the entire page.

---

### Fix #3: Dirty-Bit Narrowing, `apply_selector_flags` Bug Fix, and Targeted Size-Container-Query Hinting

This bundle removes four independent over-invalidation multipliers in ~120 lines total:

1. **Fix `apply_selector_flags` bitmask leak (`components/script/layout_dom/servo_dangerous_style_element.rs:999-1013`):**
   ```rust
   fn apply_selector_flags(&self, flags: ElementSelectorFlags) {
       let self_flags = flags.for_self();
       if !self_flags.is_empty() {
           self.element.insert_selector_flags(self_flags); // was: flags
       }
       let parent_flags = flags.for_parent();
       if !parent_flags.is_empty() &&
           let Some(p) = self.as_node().parent_element()
       {
           p.element.insert_selector_flags(parent_flags);  // was: flags
       }
   }
   ```
   Prevents `HAS_SLOW_SELECTOR` / `HAS_SLOW_SELECTOR_LATER_SIBLINGS` / `HAS_EDGE_CHILD_SELECTOR` from leaking onto child elements and over-firing `NodeDamage::Other` in `Element::children_changed` (`element.rs:5814-5833`).

2. **Stop stamping `HAS_DIRTY_DESCENDANTS` on the dirty element itself (`components/script/dom/document/document.rs:1032-1060` + `5620-5636`):**
   - Split `Document::note_dirty_element(no_gc, element)` into:
     - `note_dirty_element(no_gc, element)`: propagates `HAS_DIRTY_DESCENDANTS` only to **strict ancestors** of `element` (using `.skip(1)` on `inclusive_ancestors_in_flat_tree_unrooted` at `document.rs:1039-1052`, and **not** setting `HAS_DIRTY_DESCENDANTS` on `element` itself at `document.rs:1033`). Used by `drain_pending_restyles` (`document.rs:5632`) and `Element::restyle` (`element.rs:417,423`).
     - `note_dirty_descendants(no_gc, element)`: sets `HAS_DIRTY_DESCENDANTS` on `element` itself **and** propagates to strict ancestors. Used **only** when a child was actually inserted/removed/moved (`node.rs:629,670`, `NodeDamage::ContentOrHeritage`).
   - Also in `components/script/dom/element/element.rs:406-426` (`Element::restyle`): for `NodeDamage::ContentOrHeritage`, only insert `RestyleHint::RESTYLE_SELF` if `self.get_selector_flags().intersects(ElementSelectorFlags::HAS_EMPTY_SELECTOR | ElementSelectorFlags::RELATIVE_SELECTOR_SEARCH_DIRECTION_ANCESTOR_SIBLING)` (or `:has()` flags), instead of unconditionally rematching the parent container on every `appendChild`/`removeChild` (`document.rs:1486`).
   - Also in `vendor/stylo/style/traversal.rs:212`: remove the obsolete Layout-2013 `if cfg!(feature = "servo") && !data.damage.is_empty() { return true; }` check (since `RecalcStyle::needs_postorder_traversal()` is `false` at `components/layout/traversal.rs:85-87`, and box-tree damage runs in `compute_damage_and_rebuild_box_tree` at `components/layout/traversal.rs:99`).

3. **Skip unnecessary snapshots in `Document::element_attr_will_change` (`components/script/dom/document/document.rs:5321-5385`):**
   - Early-return at `document.rs:5327` if `!el.is_styled()` (unstyled elements will get full `MatchAndCascade` when first styled; taking an attribute snapshot + inserting into `pending_restyles` only wastes allocations and forces spurious `RestyleReason::PendingRestyles` reflows for mutations inside `display: none` or newly-built subtrees).
   - For `attr.local_name() == &local_name!("style")` (`document.rs:5338-5340`): only allocate `snapshot` / set `other_attributes_changed = true` if the stylesheet's `InvalidationMap` actually contains a `[style]` attribute selector (otherwise `RestyleHint::RESTYLE_STYLE_ATTRIBUTE` alone suffices, taking `CascadeWithReplacements` with zero invalidation walk!).

4. **Targeted size-container-query hinting & convergence plumbing (`vendor/stylo/style/` + `components/layout/layout_impl.rs`):**
   - Add `const DEPENDS_ON_SIZE_CONTAINER_QUERY = 1 << 30;` to `ComputedValueFlags` (`vendor/stylo/style/properties/computed_value_flags.rs:145`, bit 30 of `u32` is free) and `const RESTYLE_IF_AFFECTED_BY_SIZE_CONTAINER = 1 << 15;` to `RestyleHint` (`vendor/stylo/style/invalidation/element/restyle_hints.rs:71`, bit 15 of `u16` is free).
   - Set `invalidation_flags.insert(ComputedValueFlags::DEPENDS_ON_SIZE_CONTAINER_QUERY)` in `ContainerCondition::matches` (`vendor/stylo/style/stylesheets/container_rule.rs:351-353`) whenever `!self.flags.container_axes().is_empty()` (paralleling `DEPENDS_ON_CONTAINER_STYLE_QUERY`).
   - Propagate `RESTYLE_IF_AFFECTED_BY_SIZE_CONTAINER` in `RestyleHint::propagate_for_non_animation_restyle` (`restyle_hints.rs:128-156`), and check it in `needs_to_match_self` (`vendor/stylo/style/data.rs:412-432`) against `DEPENDS_ON_SIZE_CONTAINER_QUERY` and in `needs_to_recascade_self` (`data.rs:434-453`) against `USES_CONTAINER_UNITS`.
   - In `components/layout/layout_impl.rs:1247-1263` (`mark_containers_for_restyle`):
     - Insert `RestyleHint::RESTYLE_IF_AFFECTED_BY_SIZE_CONTAINER` on the changed container's children (via `propagated_hint` or a child hint bit) instead of `RestyleHint::restyle_subtree()`.
     - **Fix the iteration ≥ 1 traversal bug:** propagate `set_dirty_descendants()` from each changed container up to `root_element` (using `propagate_dirty_bit_up_to` or an ancestor walk) and update `restyle.dirty_root` to the common ancestor of the changed containers (or `root_element`) before calling `self.restyle_and_build_trees(...)` at `layout_impl.rs:1474`.
     - Replace the O(|DOM|) `collect_container_sizes` walk (`layout_impl.rs:1212-1242`) with a `Vec<OpaqueNode>` / `FxHashSet<OpaqueNode>` of known size-container elements recorded during `RecalcStyle::process_preorder` (`components/layout/traversal.rs:71-81`) and pruned when unstyled/removed, turning an O(|DOM|) full-tree walk per reflow into O(|containers|).
