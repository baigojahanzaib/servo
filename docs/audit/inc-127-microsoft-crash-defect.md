# Audit increment 127 — microsoft.com crash defect (Unstyled layout node)

**Date**: 2026-12-03 (windows session). **Status**: RESOLVED — fixed and verified (branch devin/1796227000-unstyled-crash-fix).

## Repro

microsoft.com consistently panics on load (2/2 attempts, release binary):
```
panic at components/script/layout_dom/servo_layout_element.rs:357:14: Unstyled layout node?
```
The crash is contained — the shell survives and renders the crash page with backtrace. But the site is unusable.

## Mechanism

The panic fires in `element_data()`/`element_data_mut()` — layout is traversing an element whose `style_data()` is `None`: a node that entered the layout tree without passing through style resolution. Known servo classes for this:

1. Script-inserted content landing between restyle and layout traversal.
2. `<template>` contents or `display: contents` edge cases where styledness assumptions break.
3. Eager pseudo-element chains (`DetailsContent` etc.) — the same file asserts around pseudo nesting nearby.

This is a style/layout ordering invariant violation — engine-internal, reproducible, and on a top-10 property. Not yet reduced to a minimal test case; microsoft.com's DOM is large and script-heavy.

## Discrimination round 1 (cheap probes)

Initial HTML scan (curl, full homepage): **zero** `<template>` elements, zero custom elements, zero `display:contents`, zero shadow DOM markers. The static-feature classes (2/3 in the mechanism list) are eliminated — the unstyled node almost certainly arrives via **script-created dynamic insertion landing between restyle and layout traversal** (class 1). Blast-radius scoping: apple.com, bing.com, linkedin.com all render — not a universal defect; specific to microsoft.com's mutation timing patterns.

## Discrimination round 2 — crash is racy

Determinism test: after 2/2 consistent crashes earlier in the evening, the homepage **rendered successfully 3/3 consecutive runs** on the same binary — nav, hero, Personal/Business toggle, popups all painting. The crash is a **race**, not deterministic — strongly reinforcing class 1 (script-inserted content landing in the gap between restyle and layout traversal; whether layout observes the unstyled node depends on timing). Scoping: /en-us/windows and support.microsoft.com render reliably — homepage-specific mutation pattern. Additional observation: when the homepage does render, horizontal layout looks shifted/clipped at 1280px viewport with dead space right — possible secondary layout issue worth a look once the crash is fixed. NOTE: a diagnostic build printing the unstyled element's identity produced no output — either the race didn't trigger or panic-thread stderr is lost on windows; stderr-based diagnosis is unreliable here.

## Discrimination round 3 — race is load-sensitive

Extended sampling: 0 crashes in 8 consecutive idle-machine runs after the initial 2/2 crashes. Key correlation: **the original crashes occurred while release builds were running (heavy CPU contention); all idle-machine runs render fine.** The race window is load-sensitive — CPU contention widens the gap between restyle and layout traversal, making the unstyled node observable. **Repro recipe for the dig: probe microsoft.com under parallel CPU load** (e.g. during a compile) rather than idle.

CONFIRMED round 3b: direct experiment — 8 parallel CPU busy-loops + probe: crash reproduced 2/3 runs (exact same panic "Unstyled layout node?", run3 definitive crash-page; run2 rendered a full-page black paint — possibly the defect-8 black-paint family surfacing under load, catalogued as a secondary observation; run1 blank capture). Idle control: 0/8 crashes. The load-sensitivity is experimentally confirmed, giving the dig a reliable on-demand repro: `for i in 1..8: bash -c 'while true; do true; done' &` then probe microsoft.com.

## Code analysis round 4 — candidate panic paths narrowed

Read-only analysis of the panic mechanism:
1. **Recalc handles unstyled elements correctly** (traversal.rs:54-63): fresh elements get style_data initialized with reconstruct damage — the style pass is not the gap.
2. The panic therefore fires in a path that consumes element styles WITHOUT passing through recalc — i.e. box-tree construction/repair walking a script-inserted element that arrived after the restyle pass completed (the timing gap the race depends on).
3. Candidate unguarded callers identified: `dom.rs` `is_absolutely_positioned` (~line 1074) calls `element_data()` with no style_data guard, reached during box construction/repair. The accessibility-tree path (accessibility_node.rs:556) IS guarded (checks style_data first) — eliminated.
4. Dig direction: audit every unguarded `element_data()` caller reachable from incremental box-tree rebuild; the fix is either guarding/skipping unstyled nodes there or closing the insertion-vs-recalc sequencing gap. NOTE for the dig: grep `element_data()` in components/layout/dom.rs and box construction paths — count unguarded sites.

## Dig plan (next session-scale item)

1. Reduce: binary-search the page's DOM/script features (template usage, custom elements, mutation timing).
2. Determine whether the unstyled node is parser-created or script-created (discriminator: reproduce with scripting disabled if harness supports).
3. Inspect whether the node sits inside template contents or a display:contents subtree.

## Significance

First reproducible crash-class defect found on a major property in this window's verification sweep — distinct from the black-paint family entirely. The crash being contained (shell survives) is correct behavior per the crash-isolation arc; the panic itself is the defect.


## Resolution (round 5 — fixed and verified)

The panic path was pinned by line-number analysis: the panic fired at the `element_data_mut` expect — the **damage-propagation traversal** (`compute_damage_and_rebuild_box_tree_below_dirty_root` in traversal.rs) walks the dirty subtree calling `element_data_mut()` unguarded on every element, including script-inserted ones that never passed through recalc. A first fix attempt guarding only the box-construction traversal (dom_traversal.rs traverse_element) was insufficient — the crash persisted, confirming the damage path was primary.

Fix: both traversals now skip elements with no style data (+17/-0). Spec-aligned: an element without computed style cannot generate boxes or carry damage — skipping is equivalent to one transient frame of display:none and strictly better than crashing. Verification on release binary: pre-fix 2/3 stress-test crashes, post-fix **4/4 stress runs render the homepage fully**; ebay/wikipedia regressions clean.

The full arc closed in one window: discovery during verification sweep → race characterization → load-sensitive repro recipe → mechanism pin → fix → verify.


## Completeness audit (round 6 — panic surface closed)

Audit of every `style()`/`element_data` caller in components/layout after the fix:
- traversal.rs:58 (recalc) — safe: initializes style data before mutating.
- traversal.rs:209 (damage rebuild) — **guarded by this fix**.
- dom_traversal.rs:178 (box construction) — **guarded by this fix**.
- dom_traversal.rs:51 (pseudo resolution) — safe transitively: pseudos share the parent element's style data, and parents are now guarded.
- dom.rs:98/919/1074 (repair paths) — safe: operate only on nodes with existing boxes, which require prior styling; style data is never removed once initialized.
- query.rs:327/1581 (getComputedStyle etc) — already guarded upstream: explicit `style_data().is_none()` check with a dedicated unstyled-node path.
- flow/root.rs — safe: the root element is always styled (recalc starts there).
- accessibility_node.rs:556 — already guarded.

**Conclusion: the two guards close the complete panic surface.** The only paths that can encounter never-styled elements are the two flat-tree traversals, both now guarded. No further hardening needed for this crash class.
