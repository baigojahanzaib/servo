# inc-488: CSS anchor positioning — regression triage for enablement decision

Date: 2026-12-08
Lane: Linux
Status: triage complete; recommendation KEEP OFF pending three implementation items
Preceded by: inc-487 (feature-flag WPT recovery audit)

## Background

inc-487 measured `layout_css_anchor_positioning_enabled` as the largest single cheap win
in the WPT corpus: **+8,977 net subtests** (14.28% → 81.92% of `/css/css-anchor-position`)
when enabled, at the cost of **19 regressions** in three test files. This document triages
those regressions to decide whether enabling is acceptable for a daily driver, per the
coordinator's criterion: *fallback behavior matters more than raw count*.

## Regression cluster 1: `anchor-invalid-fallback.html` — min/max sizing IACVT (8 subtests)

Failing subtests: `Invalid anchor function, min-width|min-height|max-width|max-height`
plus the four `nested` calc() variants.

**Mechanism, verified by direct webdriver probe:** an invalid `anchor-size()` function
(one with no default anchor and no fallback) inside `min-width`/`min-height`/`max-width`/
`max-height` computes to the *unresolved function itself*:

```
max-width:anchor-size(width)  →  getComputedStyle().maxWidth === "anchor-size(width)"   (wrong)
```

Per css-anchor-position-1, an invalid anchor function makes the declaration *invalid at
computed-value time* (IACVT), so the property must behave as `unset` (`none` for max-width).
The same pattern in `width`, `height`, and the inset properties is handled correctly —
those subtests pass — so the IACVT machinery exists but does not cover the min/max sizing
properties.

**Depth assessment: NOT shallow.** The IACVT-for-anchors machinery lives in vendored
stylo's computed-value/cascade pipeline (`vendor/stylo`), where anchor resolution happens
through layout-time resolvers threaded into calc node evaluation
(`style/values/computed/length_percentage.rs`). Extending correct invalidation coverage to
the min/max sizing properties means touching Gecko-inherited substitution machinery — a
stylo-level change, not a Servo-layout one.

## Regression cluster 2: `anchor-center-htb-vrl.html` — `.target 8/9/10` (3 subtests)

`anchor-center` alignment resolution in the horizontal-tb/vertical-rl writing-mode
combination. Layout-depth writing-mode awareness in `components/layout/positioned.rs`
anchor resolution. Affects only pages combining anchor-center with vertical writing modes —
a rare real-world combination, but a genuine gap.

## Regression cluster 3: `anchor-scope-shadow-all.html` (1 subtest)

`anchor-scope: all` tree-scoping across shadow boundaries is not implemented. Spec-complex
shadow-scoping machinery; rare in practice.

## Broader context: how partial is the layout implementation?

The corpus pass rate when enabled (81.9%) is dominated by parsing/cascade/serialization
correctness. Layout resolution for anchor-positioned *insets* is implemented
(`components/layout/positioned.rs`), but `anchor-size()` resolution inside sizing
properties is explicitly incomplete — see the `TODO(#50272): Resolve anchors` markers in
`components/layout/sizing.rs` and `components/layout/taffy/stylo_taffy/convert.rs`, where
anchor sizing currently falls back to the fallback value or the initial size regardless of
whether a valid anchor exists. In other words: **even the passing layout behavior is partly
an accident of fallback substitution**, and sizing of anchor-positioned elements is
incorrect in general, not just in the 8 regressed subtests.

## Fallback-hazard analysis (daily-driver impact)

- Pages that do **not** use anchor positioning: completely unaffected either way.
- Pages that use `anchor()`/`anchor-size()` **with explicit fallback values**: strictly
  better with the flag on — fallback substitution is the one part that works (the
  `Element can use <length> fallback if present` subtest *improved* FAIL→PASS).
- Pages that use anchor positioning **without** fallbacks (the common case, since the
  feature is designed to be self-contained): get partial/incorrect positioning with the
  flag on versus clean degradation to their non-anchor layout with the flag off. This is
  the classic partial-implementation regression hazard, and with ~18% of the feature's own
  tests still failing, visible breakage on real anchor-positioned sites is likely, not
  theoretical.

## Decision

**Keep `layout_css_anchor_positioning_enabled` OFF.** The regressions are now genuinely
understood, but they are symptoms of incomplete core resolution machinery (#50272), not
shallow bugs. Enabling today trades correct cascade parsing for incorrect layout of the
very elements the feature targets — the wrong direction for a daily driver.

**Ordered remaining work before re-evaluation:**

1. Implement `anchor-size()`/`anchor()` resolution in sizing contexts — close out the
   `TODO(#50272)` items in `components/layout/sizing.rs`,
   `components/layout/style_ext.rs`, and the taffy conversion paths.
2. Extend IACVT coverage to min/max sizing properties in vendored stylo (or verify that
   item 1 makes it moot — once anchors actually resolve, invalidity becomes observable
   only for genuinely missing anchors).
3. Implement writing-mode-aware `anchor-center` resolution in `positioned.rs`.
4. Implement `anchor-scope: all` shadow tree scoping.
5. Re-run the on/off intersection comparison; enable when the regression count reaches
   zero or near-zero.

The +8,977 subtests remain available the moment items 1–2 land; they are deferred, not
abandoned.
