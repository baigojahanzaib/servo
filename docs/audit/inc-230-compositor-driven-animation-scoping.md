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
