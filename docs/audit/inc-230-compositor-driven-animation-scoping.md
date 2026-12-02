# Increment 230 — compositor-driven animation scoping (entry note)

Status: scoped entry created before implementation; no mechanism conclusion yet.

## Why this is queued

inc-77's refreshed master table identifies compositor-driven animations as a
structural open P1+ item. The intended optimization is to run compositor-safe
animations (initially opacity/transform) in the compositor/WebRender timeline
without forcing script/style/layout work per frame.

## Initial code leads

- Web Animations model lives in `components/script/dom/animations/`:
  `Animation`, `AnimationEffect`, `AnimationTimeline`, `KeyframeEffect`.
- `Animation` mirrors some state into `style::animation::Animation` and uses
  states such as `Paused(progress)` / `Canceled`; animation sampling appears
  style-driven rather than compositor-driven.
- `AnimationEffect` registers/unregisters with the document animation manager;
  this is a likely bridge point for classifying compositor-eligible effects.
- Need next inspect `components/script/dom/document/animation_manager.rs`,
  layout animation damage propagation, and compositor/WebRender transaction
  paths for existing timestamp/property-binding support.

## Scoping questions

1. Which properties are representable as compositor-only animation values in
   the current WebRender version?
2. Does Servo's WebRender transaction API already expose animation/property
   bindings, or must times be sampled in the compositor before display-list
   generation?
3. Can CSS animations and Web Animations share one representation at the
   effect level, or do they require separate bridges?
4. What invalidation is still required for start/pause/cancel/finish events,
   and how are `finished` promises/events kept accurate?
5. How are transforms/opacity mapped from layout boxes to WebRender spatial or
   opacity nodes, and when are those nodes stable across display-list rebuilds?

## Non-goals for the first increment

- scroll-driven animations;
- view transitions;
- paint/layout-affecting properties;
- JS callback elimination or semantic shortcuts that change Web Animations
  timing/event behavior.


## Architecture findings from code inspection

### Existing WebRender capability is sufficient for the first slice

WebRender 0.70 already supports externally-updated animated properties:
`DynamicProperties` contains independent vectors of transform, float, and
color `PropertyValue`s. `Painter::add_dynamic_properties_to_transaction`
resets and appends those values at frame-generation time. The display-list
side already supports dynamic bindings:

- reference-frame transforms accept `PropertyBinding<LayoutTransform>`;
- opacity is represented as `FilterOp::Opacity(PropertyBinding<f32>, f32)`;
- paint already uses this machinery for pinch zoom transforms and caret color.

There is also an existing paint-side animation owner,
`components/paint/web_content_animation.rs`. It is explicitly designed as a
future home for paint-side animations but currently implements only caret
blinking.

### Current CSS/Web-Animations path is style/layout-driven

Script Web Animations are converted into stylo `Animation` entries through
`AnimationManager::register_script_animation` → `ScriptAnimationInput` →
`ElementAnimationSet::compile_script_inputs`. CSS animations also end up as
stylo `Animation` entries. On every animation tick,
`update_animations_and_send_events` calls
`mark_animating_nodes_as_dirty`; active animations dirty their target nodes for
style, causing animation sampling inside stylo, then layout/display-list
rebuild and paint. This is the structural cost inc-77 calls out.

### Narrow feasible first slice

A first implementation should handle only effects that satisfy all of:

- exactly one running animation on the element;
- the animation changes only `transform` or only `opacity` (not both in the
  first slice, because composition/ordering must be designed deliberately);
- no active transition or additional animation touches the same property;
- replace composition only (no add/accumulate initially);
- no percentage-dependent transform interpolation requiring layout geometry
  changes after the initial style resolution;
- finite timing representable in the serialized keyframe data; infinite
  animations are possible but lifecycle/event handling must still be designed.

The key implementation bridge is metadata alongside `PaintDisplayListInfo`:
layout already emits dynamic `PropertyBinding`s when building the WebRender
display list, while `PaintDisplayListInfo` already carries caret binding
metadata to paint. A generalized version can carry a compact serializable
animation representation plus the binding keys used for transform/opacity.

### Hardest part is semantics, not matrix interpolation

The difficult constraints are Web Animations/CSS object semantics:

- `getComputedStyle()` must expose the current animated value synchronously;
- `Animation` start/pause/cancel/finish/playback-rate state remains owned by
  script;
- CSS animation/transition events and Web Animations finish promises/events
  must fire at correct times;
- style changes, DOM removal, and display-none transitions must cancel or
  re-home the paint-side animation;
- multiple animations composing one property cannot be represented as one
  dynamic binding without implementing composition in the sampler.

Therefore a correct phased design is:

1. keep script/style ownership and lifecycle authoritative;
2. compile eligible animations into a serializable paint-side representation;
3. emit dynamic bindings and initial values in the display list;
4. extend `WebContentAnimator` to sample those animations and append
   transform/float dynamic properties;
5. suppress per-frame `NodeDamage::Style` only when every active animation on
   that node is paint-side eligible;
6. retain precise boundary timers for iteration/finish/cancel events and make
   computed-style queries synchronously force a style/sample flush.

Step 6 is the semantic risk. A cheaper intermediate milestone is still
valuable: script samples once per frame but only sends dynamic properties,
avoiding restyle/layout/display-list rebuild. That is not truly
compositor-driven, but it validates the binding/update pipeline before moving
sampling into paint.

## Recommended next implementation increment

Prototype the intermediate milestone behind a preference:

- target a simple `transform: translateX(...)` CSS animation fixture;
- emit a dynamic transform binding;
- script samples animation progress each frame and sends only
  `DynamicProperties` values;
- measure restyle/layout/display-list suppression visually and with
  `FEATHER_DIAG` frame counters;
- then decide whether full paint-side keyframe sampling is justified.

This ordering separates display-list/binding correctness from the much larger
object-lifecycle redesign.
