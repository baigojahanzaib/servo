### Ranked Verdict

1. **Best & Minimal Correct Path — Reuse `DocumentAnimationSet` + `CascadeOrigin::Animations` by extending vendored Stylo (`vendor/stylo/style/servo/animation.rs`) with a script-animation slot.** Do **not** build a parallel cascade/sampling path, and do **not** inject WA-API animations into the existing CSS `ElementAnimationSet.animations` vec unmodified.
2. **Non-viable shortcut (rejected)** — Interpolating in `script` and mutating `element.style` directly: wrong cascade origin (`style` attr vs `CascadeOrigin::Animations`), clobbers author inline styles, and cannot resolve relative units (`%`, `em`, `var()`, `currentColor`, logical props) or implicit `0%`/`100%` base styles.

---

### 1. Can `AnimationManager` / `ElementAnimationSet` accept script-created animations?

**Not as-is — `ElementAnimationSet.animations` is hardwired to CSS-declared animations in 4 places, though `DocumentAnimationSet` itself is already the right transport.**

- **Data model is generic at the map level**: [`DocumentAnimationSet`](vendor/stylo/style/servo/animation.rs#L1655-L1659) is `Arc<RwLock<FxHashMap<AnimationSetKey, ElementAnimationSet>>>` keyed only by `(OpaqueNode, Option<PseudoElement>)` ([`AnimationSetKey`](vendor/stylo/style/servo/animation.rs#L1616-L1622)), shared directly between `Document`'s [`AnimationManager`](components/script/dom/document/animation_manager.rs#L59) and layout's [`SharedStyleContext`](components/layout/layout_impl.rs#L1032-L1044).
- **Hardwired blockers if pushed into `ElementAnimationSet.animations`**:
  1. **Auto-cancellation on restyle**: [`ElementAnimationSet::update_animations_for_new_style`](vendor/stylo/style/servo/animation.rs#L1297-L1301) calls [`Animation::is_cancelled_in_new_style`](vendor/stylo/style/servo/animation.rs#L606-L617), which cancels any entry whose `name` is absent from `new_style.get_ui().animation_name_iter()`.
  2. **Spurious CSS events**: [`AnimationManager`](components/script/dom/document/animation_manager.rs#L150-L169) unconditionally fires CSS `animationstart`/`animationiteration`/`animationend`/`animationcancel` DOM events on the target node for every item in `set.animations` ([`start_pending_animations`](components/script/dom/document/animation_manager.rs#L373-L384), [`finish_running_animations`](components/script/dom/document/animation_manager.rs#L409-L420), [`handle_canceled_animations`](components/script/dom/document/animation_manager.rs#L458-L468)). WA-API animations must fire `finish`/`cancel` on the `Animation` `EventTarget`, not CSS `AnimationEvent`s on `Element`.
  3. **Private keyframe compilation**: [`ComputedKeyframe`](vendor/stylo/style/servo/animation.rs#L293) and `Animation.computed_steps` are private and require Stylo's `StyleResolverForElement` + element `ComputedValues` to resolve.
  4. **Lifecycle mismatch**: [`matching.rs`](vendor/stylo/style/matching.rs#L785-L791) and [`do_post_reflow_update`](components/script/dom/document/animation_manager.rs#L210-L230) drop/cancel animations based on CSS rules and rendering state, and [`style::animation::Animation`](vendor/stylo/style/servo/animation.rs#L561-L602) uses seconds (`f64`), lacks `playbackRate`, `holdTime`, `endDelay`, `iterationStart`, and divides by zero if `duration == 0.0` ([`animation.rs:853`](vendor/stylo/style/servo/animation.rs#L853)).

**Verdict**: Stylo is vendored in-repo ([`Cargo.toml:470-478`](Cargo.toml#L470-L478)). Adding a separate `script_animations: Vec<ScriptAnimation>` (or `AnimationSource::Script(u64)`) inside `ElementAnimationSet` avoids building a parallel sampling/cascade pipeline while bypassing all 4 CSS assumptions.

---

### 2. How CSS keyframes reach computed style — and where WA-API plugs in

**Stylo handles both keyframe compilation and per-frame interpolation during restyle/cascade:**

1. **Keyframe compilation (during restyle)**: [`Element::process_animations_for_style`](vendor/stylo/style/matching.rs#L705-L807) → [`maybe_start_animations`](vendor/stylo/style/servo/animation.rs#L1812-L1932) → [`ComputedKeyframe::generate_for_keyframes`](vendor/stylo/style/servo/animation.rs#L418-L556). Each keyframe's `PropertyDeclarationBlock` is cascaded against the element's `base_style` via [`IntermediateComputedKeyframe::resolve_style`](vendor/stylo/style/servo/animation.rs#L230-L270), extracted as `AnimationValue::from_computed_values`, composited, and cached in `computed_steps`.
2. **Frame tick → dirtying (script side)**: [`script_thread.rs:1234`](components/script/event_loop/script_thread.rs#L1234) → [`Document::update_animations_and_send_events`](components/script/dom/document/document.rs#L5704-L5727) → [`AnimationManager::mark_animating_nodes_as_dirty`](components/script/dom/document/animation_manager.rs#L123-L144) marks every node in `sets` (that is also in `rooted_animation_nodes`) with `NodeDamage::Style`.
3. **Per-frame sampling (during Stylo rule collection)**:
   - [`StyleResolverForElement::match_primary`](vendor/stylo/style/style_resolver.rs#L505) → [`TElement::animation_declarations`](vendor/stylo/style/dom.rs#L510-L519) (gated on `self.may_have_animations()` = [`NodeFlags::HAS_EVER_ANIMATED`](components/script/layout_dom/servo_dangerous_style_element.rs#L166-L176)) → [`animation_rule`](components/script/layout_dom/servo_dangerous_style_element.rs#L178-L189) → [`DocumentAnimationSet::get_animation_declarations`](vendor/stylo/style/servo/animation.rs#L1688-L1702).
   - [`ElementAnimationSet::get_value_map_for_active_animations`](vendor/stylo/style/servo/animation.rs#L1600-L1611) calls [`Animation::get_property_declaration_at_time`](vendor/stylo/style/servo/animation.rs#L843-L1013), interpolates `AnimationValue`s via [`PropertyAnimation::calculate_value`](vendor/stylo/style/servo/animation.rs#L76-L87), and packs them into `PropertyDeclarationBlock::from_animation_value_map(&map)`.
   - [`RuleCollector::collect_animation_rules`](vendor/stylo/style/rule_collector.rs#L499-L531) injects that block at **`CascadeOrigin::Animations`** (the exact spec level for WA-API, even noted in the comment at line 509).
   - For newly-compiled animations on frame 0, [`matching.rs:561-600`](vendor/stylo/style/matching.rs#L561-L600) immediately replaces the `CascadeOrigin::Animations` rule node and re-cascades.

**Where WA-API plugs in**:
- **Compilation**: Push uncompiled `KeyframesAnimation` (built from `KeyframeEffect.keyframes`) + timing into `ElementAnimationSet.script_animations`, then compile `computed_steps` lazily inside [`process_animations_for_style`](vendor/stylo/style/matching.rs#L753-L767) when `computed_steps` is `None` (returning `dirty = true` so `matching.rs:561` re-cascades frame 0 immediately).
- **Sampling**: Append sampling of `self.script_animations` (in composite order, after CSS animations) inside [`ElementAnimationSet::get_value_map_for_active_animations`](vendor/stylo/style/servo/animation.rs#L1600-L1611) and include them in `has_active_animation()` / `needs_animation_ticks()` / `is_empty()`.

---

### 3. What `DocumentTimeline` tracks & what advances it

- **State**: Only `current_time: Cell<time::Duration>` on base [`AnimationTimeline`](components/script/dom/animations/animationtimeline.rs#L16-L24) and `origin_offset: time::Duration` on [`DocumentTimeline`](components/script/dom/animations/documenttimeline.rs#L21-L32). It tracks **no** list of animations, and `Document` holds only its single default `timeline: Dom<DocumentTimeline>` ([`document.rs:659`](components/script/dom/document/document.rs#L659)).
- **What advances it**:
  - **Runtime**: *Only* [`Document::update_animations_and_send_events`](components/script/dom/document/document.rs#L5704-L5708) via [`script_thread.rs:1234`](components/script/event_loop/script_thread.rs#L1234) → `self.timeline.update(self.window())` (`CrossProcessInstant::now() - navigation_start - origin_offset`, [`documenttimeline.rs:71-76`](components/script/dom/animations/documenttimeline.rs#L71-L76)).
  - **Tests only**: [`Document::advance_animation_timeline_for_testing`](components/script/dom/document/document.rs#L5638-L5643) → `advance_specific(delta)` (when `layout_animations_test_enabled`).
- **Two traps**:
  1. **Stale time after idle**: When no animations are running, no frames tick, so `document.timeline.currentTime` stays frozen at the last frame's timestamp until the next rendering opportunity. Calling `el.animate()` after idle must either refresh the timeline or keep `start_time = None` (pending) until the first `update_animations_and_send_events` tick resolves it — otherwise the animation instantly finishes on frame 1.
  2. **Custom `new DocumentTimeline()`**: Never registered with `Document`, so never updated after construction. (Fine to defer for the `element.animate()` default-timeline case.)

---

### 4. Concrete Minimal Step List

1. **Fix `KeyframeEffect` options & offset computation** (currently silently broken!):
   - [`components/script/dom/animations/keyframeeffect.rs:99-135`](components/script/dom/animations/keyframeeffect.rs#L99-L135): Stop ignoring `_options`! Convert `UnrestrictedDoubleOrKeyframeEffectOptions` into `OptionalEffectTiming` and call the already-implemented [`AnimationEffect::update_the_timing_properties`](components/script/dom/animations/animationeffect.rs#L94-L217).
   - [`components/script/dom/animations/animationeffect.rs:80`](components/script/dom/animations/animationeffect.rs#L80): Fix default `iteration_count` from `Default::default()` (`0.0`) to `1.0` (spec default in [`AnimationEffect.webidl:19`](components/script_bindings/webidls/AnimationEffect.webidl#L19)).
   - [`keyframeeffect.rs`](components/script/dom/animations/keyframeeffect.rs): Add helper to compute missing keyframe offsets (spec §5.3.2: last=`1.0`, first=`0.0`, evenly distribute `None` runs — needed for `[{opacity:0},{opacity:1}]`), parse per-keyframe `easing_function`, and build a [`style::stylesheets::keyframes_rule::KeyframesAnimation`](vendor/stylo/style/stylesheets/keyframes_rule.rs#L446-L462) (inserting synthetic `KeyframesStepValue::ComputedValues` at `0%`/`100%` if absent).

2. **Expose WebIDL & timing state on DOM `Animation`**:
   - [`components/script_bindings/webidls/Animation.webidl`](components/script_bindings/webidls/Animation.webidl): Uncomment `play()`, `pause()`, `cancel()`, `finish()`, `playState` (+ `enum AnimationPlayState`), `startTime`, `currentTime`, `playbackRate`, `pending`, `onfinish` (and `finished` promise if needed by framer-motion), plus minimal `AnimationPlaybackEvent.webidl` (or dispatch `Event("finish")` as bare minimum; `AnimationPlaybackEvent` is ~40 lines). Note pref `dom_web_animations_enabled` defaults `false` in [`components/config/prefs.rs:590`](components/config/prefs.rs#L590).
   - [`components/script/dom/animations/animation.rs`](components/script/dom/animations/animation.rs): Add `id: u64`, `start_time: Cell<Option<f64>>` (ms), `hold_time: Cell<Option<f64>>` (ms), `playback_rate: Cell<f64>` (`1.0`), `pending_task: Cell<Option<PendingTask>>`, `finished_dispatched: Cell<bool>`.
   - Implement spec formulas:
     - `current_time()` = `hold_time` if `Some`, else `(timeline_ms - start_time) * playback_rate`.
     - `play_state()` = `"idle"` / `"running"` / `"paused"` / `"finished"` (comparing `current_time` vs `effect.end_time()` = `max(0, start_delay + active_duration + end_delay)`).
     - `play()` (auto-rewind): if `current_time` is `None` or `>= end_time`, set `hold_time = Some(0.0)`; set `pending_task = Some(Play)`; register with `AnimationManager`, root target node, set `NodeFlags::HAS_EVER_ANIMATED`, dirty target with `NodeDamage::Style`, and notify `ChangeRunningAnimationsState(AnimationsPresent)` so vsync starts!
   - [`components/script/dom/element/element.rs:5318`](components/script/dom/element/element.rs#L5318): Replace `// TODO: Step 6` with `animation.play(cx)`.

3. **Add `ScriptAnimation` channel to vendored Stylo**:
   - [`vendor/stylo/style/servo/animation.rs`](vendor/stylo/style/servo/animation.rs):
     - Add `pub struct ScriptAnimation` (id, raw `Option<KeyframesAnimation>`, `computed_steps: Option<Box<[ComputedKeyframe]>>`, `start_time: Option<f64>` (s), `hold_time: Option<f64>` (s), `duration`, `delay`, `end_delay`, `fill_mode`, `iteration_count`, `direction`, `default_timing_function`, `default_composition`, `state`).
     - Store `pub script_animations: Vec<ScriptAnimation>` on [`ElementAnimationSet`](vendor/stylo/style/servo/animation.rs#L1180-L1190).
     - Update `has_active_animation()`, `is_empty()`, `needs_animation_ticks()`, `running_animation_and_transition_count()`, and `get_value_map_for_active_animations()` to include `script_animations` (guard `duration == 0.0` so `fill: 'forwards'` emits the end keyframe without `NaN`!).
   - [`vendor/stylo/style/matching.rs:731-806`](vendor/stylo/style/matching.rs#L731-L806):
     - In `process_animations_for_style`, compile any `script_animation` whose `computed_steps.is_none()` using `ComputedKeyframe::generate_for_keyframes` + `new_values` (`base_style`) and set `animation_set.dirty = true`.
     - Do **not** run `is_cancelled_in_new_style` on `script_animations`; retain finished ones when `fill_mode` is `Forwards | Both` (or until `cancel()`).

4. **Wire per-frame tick, hold, and `finish` event in `AnimationManager`**:
   - [`components/script/dom/document/animation_manager.rs`](components/script/dom/document/animation_manager.rs):
     - Hold `script_animations: DomRefCell<Vec<Dom<dom::animation::Animation>>>` (roots active/filling animations so GC can't collect `el.animate(...)` when caller discards the return value — critical for fire-and-forget `el.animate(...)`!).
     - On `play()`: insert `ScriptAnimation` into `self.sets` under `AnimationSetKey::new_for_non_pseudo(target.to_opaque())`, root target in `rooted_animation_nodes`, set `NodeFlags::HAS_EVER_ANIMATED`, call `target.dirty(no_gc, NodeDamage::Style)`, and call `update_running_animations_presence(window, true)` immediately.
     - In [`update_for_new_timeline_value`](components/script/dom/document/animation_manager.rs#L146-L172):
       - Resolve `Pending(Play)` animations: set `start_time = Some(now_ms - hold_time / playback_rate)`, `hold_time = None` (syncing to `ScriptAnimation` in `self.sets`).
       - Check finish condition (`current_time >= end_time`): clamp `hold_time = Some(end_time)`, mark `ScriptAnimation` `Finished` (retaining in `self.sets` if `fill` is `Forwards | Both`, removing otherwise), queue a WA-API `finish` event on the `Animation` target, and if `fill: forwards` keep `target` dirty for one final restyle so the clamped `1.0` end keyframe commits to computed style.
       - Update `update_running_animations_presence` so vsync stops once all running animations finish (note: currently `update_running_animations_presence` is only called in `do_post_reflow_update` at [`animation_manager.rs:233`](components/script/dom/document/animation_manager.rs#L233)).
     - In [`send_pending_events`](components/script/dom/document/animation_manager.rs#L621-L711): dispatch queued `finish` events on the `Animation` `EventTarget` (and resolve `finished` promise if implemented).

---

### Hardest Part (Honest Flag)

**State synchronization & lifecycle edge cases between JS-side `dom::Animation` and Stylo-side `ScriptAnimation` (especially first-frame timing + GC rooting + restyle invalidation):**
1. **Stale timeline / first-frame race**: Calling `el.animate()` after an idle period hits a stale `DocumentTimeline`, AND `may_have_animations()` (`NodeFlags::HAS_EVER_ANIMATED`) + `rooted_animation_nodes` + `ChangeRunningAnimationsState(AnimationsPresent)` must all be armed *before* the next restyle or vsync will never fire and Stylo will skip `animation_declarations()` entirely.
2. **Double-ended `base_style` dependency**: `ComputedKeyframe::generate_for_keyframes` bakes `base_style` into implicit `0%`/`100%` keyframes and `em`/`%` values at compile time inside Stylo's parallel traversal. If the target element isn't styled yet (e.g. just appended to DOM before first layout) or its underlying style changes mid-animation, `computed_steps` must be compiled lazily on first restyle and invalidated on relevant style changes; getting the first restyle to both compile `computed_steps` *and* re-cascade frame 0 (`matching.rs:561`) cleanly without losing the animation in `do_post_reflow_update` (`is_being_rendered_or_delegates_rendering` at [`animation_manager.rs:212`](components/script/dom/document/animation_manager.rs#L212)) is the trickiest invariant to get right.
3. **Final frame with `fill: 'forwards'`**: When `now` crosses `end_time`, `update_for_new_timeline_value` transitions the animation to `Finished` *before* `mark_animating_nodes_as_dirty` runs — you must ensure that final restyle still samples the clamped `1.0` keyframe *and* keeps the entry in `ElementAnimationSet` (unlike `none`), while still letting `needs_animation_ticks()` return `false` so Servo doesn't spin at 60fps forever holding a finished animation.
