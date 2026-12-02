# inc-234 — compositor transform animation implementation plan

## Goal

Implement the intermediate milestone recommended by inc-230: keep script-side
sampling semantics, but emit WebRender dynamic transform properties for narrow
transform-only animations instead of dirtying style/layout/display-list every
tick. This is a measurement milestone, not a claim of full compositor-driven
Web Animations.

## Current architecture facts

- CSS/Web animation sampling is owned by script. `AnimationManager` marks
  animated nodes dirty every timeline tick; layout receives
  `DocumentAnimationSet` plus `animation_timeline_value` in each reflow.
- Layout already has access to the active animation set while constructing the
  style/layout context (`LayoutContext.style_context.animations`).
- A CSS transform becomes a WebRender reference frame in
  `layout/display_list/stacking_context.rs`; the serialized node is
  `ReferenceFrameNodeInfo` in `shared/paint/display_list.rs`.
- `layout/display_list/mod.rs` currently emits that transform as
  `PropertyBinding::Value(*info.transform.to_transform())`.
- WebRender already supports dynamic transforms through
  `PropertyBinding::Binding(PropertyBindingKey<LayoutTransform>, fallback)` and
  `Transaction::append_dynamic_properties`.
- Paint already owns dynamic-property transactions for pinch zoom and caret:
  `Painter::add_dynamic_properties_to_transaction` resets and re-sends all
  dynamic transform/color values. New transform animation values must be merged
  into this exact transaction path; sending a second reset would erase pinch
  zoom/caret state.

## Key ownership problem

This is the first implementation decision and the main hidden trap.

Caret animation uses a pipeline-id-derived key because there is only one caret
key per pipeline. Transform animations need many concurrent keys. Keys cannot
be based directly on `OpaqueNode` pointer values: node addresses can be reused
after DOM destruction, causing a new animation to collide with a stale key.
Painter-side allocation alone is also insufficient because layout must serialize
the binding before paint sees the display list.

Recommended mechanism: add a per-pipeline monotonically increasing transform
binding allocator in layout state, never reset within the pipeline lifetime.
Serialize `(opaque_node, key, base_transform, animation_identity)` metadata in
display-list information. Because keys are per-pipeline unique and never reused,
stale entries are harmless until pipeline teardown clears all dynamic state.
`animation_identity` should include the script animation object/name so a node
with a replacement animation does not accidentally reuse state.

## Narrow eligibility for milestone one

Enable only when all of the following hold:

1. exactly one running animation affects the element;
2. its keyframes animate only longhand `transform` (not independent
   translate/rotate/scale, opacity, filters, motion-path, or custom properties);
3. composition is replace;
4. the element already creates a normal transform reference frame;
5. no `transform-style: preserve-3d`, perspective pairing, or non-invertible
   transform edge case is involved;
6. the feature is behind a new preference, default off until measured.

Everything else keeps today's restyle/display-list path.

## Implementation sequence

1. Extend serialized display-list metadata with a vector of transform animation
   bindings: node identity, key, fallback transform, and animation identity.
2. During style/layout, compute the eligible-node set from
   `DocumentAnimationSet` for the current timeline value.
3. When stacking-context construction creates an eligible reference frame,
   store a binding key in `ReferenceFrameNodeInfo` or adjacent metadata and
   emit `PropertyBinding::Binding(key, current_transform)` instead of `Value`.
4. Extend paint-side `PipelineAnimations` beyond caret: retain the display-list
   binding table and expose current transform `PropertyValue`s.
5. Merge those values into `Painter::add_dynamic_properties_to_transaction` in
   the same `DynamicProperties` batch as pinch zoom.
6. Script continues sampling each frame for correctness, but for eligible
   animations it sends only the sampled transform/property update rather than
   dirtying the node for full restyle/layout. This is the milestone's central
   semantic compromise and must be preference-gated.
7. Handle lifecycle conservatively: finish/cancel/pause/composition change/DOM
   removal or any non-transform property immediately falls back to the legacy
   dirty-node path and one full display-list rebuild.

## Measurement harness

Fixture: one absolutely positioned element animating
`transform: translateX(0) -> translateX(400px)` linearly for at least 5s.
Measure on release builds:

- restyle/layout/display-list counts or instrumentation markers per second;
- paint transaction count and dynamic-property application;
- visual frame progression by screenshots/probe pixels;
- `getComputedStyle` sampled during animation (must remain correct);
- control cases: opacity-only animation, width animation, transform plus
  opacity animation — all must stay on the legacy path.

Success criterion is not merely that the box moves. It must move while avoiding
the per-tick fragment/display-list rebuild. If dynamic properties move but
script still dirties layout, the milestone is a no-op and should be documented
as such.

## Risks explicitly not solved in milestone one

- paint-side keyframe sampling or interpolation;
- independent transform properties and composition;
- correctness of events/promises if script sampling is throttled;
- multiple concurrent transform animations on one node;
- stale dynamic keys across display-list rebuilds;
- hit-testing/geometry queries using stale layout positions between rebuilds.

The last two are why the first implementation should be narrow and measurable
rather than a broad behavior switch.

## Implementation notes from source inspection

- `style::animation::Animation` already carries `name`, `started_at`,
  `duration`, iteration state, `state`, direction, `is_script`, and
  `number_of_animating_properties`.
- The exact animated-property bitset exists as private
  `Animation::properties_changed: PropertyDeclarationIdSet`; milestone one will
  need a narrow accessor or helper in stylo such as
  `is_single_transform_only_animation()` rather than duplicating keyframe
  walking in layout.
- `DocumentAnimationSet` is shared through `Arc<RwLock<...>>`, so layout can
  query the active set without new cross-thread ownership. It already does this
  for style resolution; the new work is using that information during fragment
  or display-list construction.
- `AnimationState::needs_to_be_ticked` is private today. Eligibility should use
  public/added helpers rather than reimplementing lifecycle semantics in
  layout.

## Concrete attachment points

- `PaintDisplayListInfo` is the right transport for layout-to-paint animation
  metadata. It already carries `caret_property_binding` and is consumed by
  `Painter` before `PipelineAnimations::handle_new_display_list`.
- `BaseFragment.tag` already carries the `OpaqueNode` and pseudo-element chain
  for non-anonymous fragments, so stacking-context construction can key
  eligibility without new DOM plumbing.
- `ReferenceFrameNodeInfo` is the right serialized place for an optional
  transform binding key, because `layout/display_list/mod.rs` already matches
  on that node when deciding `PropertyBinding::Value` versus what should become
  `PropertyBinding::Binding`.
- Any implementation that bypasses these existing ownership boundaries (for
  example script directly guessing spatial nodes) should be treated as a
  prototype artifact, not the mergeable mechanism.

## Largest unresolved design dependency

The intermediate milestone still needs a way to calculate the animated transform
without invoking full style resolution. Today the authoritative interpolation
lives inside stylo's private keyframe/`PropertyAnimation` machinery and is only
applied while computing element style. `getComputedStyle` is not a valid sampling
source because it forces the very style/layout work this milestone is meant to
avoid. Before wiring display-list bindings, implement a narrow stylo helper that
evaluates one already-validated transform-only `Animation` at a timeline value
and returns a computed transform value. That helper is a prerequisite commit,
and its output must exactly match the existing style-path interpolation for the
same animation/time.

Correction after further source inspection: the sampling primitive mostly
already exists. `ElementAnimationSet::get_value_map_for_active_animations(now)`
is public and internally uses the same private per-animation interpolation path
as style resolution. Milestone one does not need a new interpolation engine; it
needs only narrow property classification/extraction from the resulting
`AnimationValueMap`, plus proof that the map output bits can be converted into
exactly the same layout transform representation used by normal styling.
