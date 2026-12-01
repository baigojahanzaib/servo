# Animation-only traversal driver — implementation design (2026-12-01)

## Finding

Servo pays a full normal restyle per animation tick. The gecko-style animation-only
fast path EXISTS in the stylo tree but is dead code: `TraversalFlags::for_animation_only`
is never set anywhere in servo (layout_impl.rs uses only `empty()` / `ForCSSRuleChanges`).

## What exists (verified in-tree)

- `replace_single_rule_node` + cascade-with-replacements path — vendor/stylo/style/matching.rs:120-190.
  In animation-only mode the cascade skips selector matching/invalidation and only swaps
  the animation/transition/SMIL rule nodes: the entire win.
- Per-element `animation_rule()` / `transition_rule()` computed lazily from
  `current_time_for_animations` at cascade time — components/script/layout_dom/servo_dangerous_style_element.rs:178-200.
- `RestyleHint::RESTYLE_CSS_ANIMATIONS` / `RESTYLE_CSS_TRANSITIONS` / `for_animations()` processing
  in the animation-only branch of the cascade-replacement logic.
- DocumentAnimationSet infrastructure (merged #250 lock-gate).

## What's missing — the driver

1. **Tick-side dirtying**: script's animation_manager currently dirties animating elements
   with normal restyle hints. In animation mode it must instead dirty with
   `RestyleHint::RESTYLE_CSS_ANIMATIONS` (or TRANSITIONS per animation type) so the
   replacement branch engages.
2. **Traversal entry**: in `restyle_and_build_trees` (components/layout/layout_impl.rs:1627),
   when the reflow is purely animation-driven (dirtying only came from animation ticks,
   no stylesheet changes, no DOM mutations), set the animation-only flag in TraversalFlags
   instead of empty(). Likely needs a new flag bit or reuse of gecko's semantics — check
   vendor/stylo/style/traversal_flags.rs for what exists.
3. **Mixed traversals**: when both mutations and animations are dirty, gecko runs two
   traversals (normal then animation-only). Simplest correct first version: only use the
   animation-only pass when the dirty set is PURELY animation-sourced; otherwise the
   normal path (which must then also re-apply animations — verify it does via
   current_time_for_animations since animation_rule is computed at cascade time).

## Traps (verify before implementing)

- **Transition starting**: `start_transitions_if_applicable` runs in the NORMAL cascade
   (servo/animation.rs update_transitions) comparing before/after-change styles. The
   animation-only pass must NOT restart transitions — check how the replacement path
   skips or handles this.
- Box-tree damage: animated transform/opacity changes ideally damage only paint, not
   layout — check what LayoutDamage the animation-only cascade produces; if it forces
   relayout the win shrinks massively (fragment-layout is small in measurements but
   box-tree/display-list are not).
- `apply_active_animations` is NOT the per-tick path — transition bookkeeping only.
- The v3 bench (/tmp/benchmeasure.sh design in FEATHER_MEMORY sec1zt673) + [layoutphase]
   telemetry are the verification rig: expect styling cost to drop toward zero for the
   ticking component; the residual floor is box-tree/display-list.
