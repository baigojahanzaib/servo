# Experimental CSS anchor geometry: initial native acceptance gate

## Motivation

The inc-487 audit measured +8,977 net WPT subtests (14.28% to 81.92% of
/css/css-anchor-position) for the feature preference, but inc-488 explicitly
rejected shipping it with incomplete resolution. These are prior on/off
measurements, not results of this change.

The previous Servo layout conversions for anchor-size() and anchor() used
fallback/initial values instead of geometry. This change introduces an
experimental layout-time resolver at the existing absolute layout stage, after
the containing block's in-flow children have been laid out.

## Implemented lane

- Original in-flow fragment prefix is identified by the actual hoisted target's
  placeholder identity; named candidates are searched in reverse order.
- A candidate is currently a preceding direct in-flow, non-pseudo,
  non-flex/grid-reordered, non-transformed box in the same containing block.
  Explicit names and named position-anchor are supported. Matching uses the
  current cascade-scope representation; it is NOT a full shadow-tree identity
  or anchor-scope implementation.
- Resolve physical and logical anchor-size dimensions against border-box
  geometry. Non-self logical keywords use the containing block's writing mode;
  self keywords use the target's writing mode.
- Resolve six physical preferred/min/max sizing longhands, four insets, four
  margins, direct functions, nested CSS math, fallback calculations, and
  invalid used-value defaults. Logical longhands are mapped to the physical
  properties by the existing cascade.
- Resolve anchor() offsets from the absolute containing block, including
  right/bottom distances, logical sides, percentage sides, and wrong-axis
  fallback behavior.
- Preserve ordinary percentage bases and original calc clamping mode through
  the vendored Stylo mapping method. No computed declaration or author DOM
  style is modified. A private copy of the used-value style is fed into the
  existing absolute sizing/box-model solvers, not installed on the fragment.
- Treat anchor-name, anchor-scope and position-anchor changes as layout damage.
  Avoid independent absolute layout roots while the feature preference is on;
  bypass old outer-fragment reuse for anchor-dependent targets even if their
  content size is unchanged. This is conservative and may cost performance on
  feature-on pages; dependency-aware cache invalidation remains future work.
- Serial and parallel absolute batches read the same initial fragment prefix.
  No preference default, WPT expectation, or scoreboard is changed.

## Explicitly not complete

General acceptable-anchor selection (including following in-flow anchors,
nested descendants/ancestors, previously laid out absolute anchors, full
tree/scope identity, fragmentation and transformed geometry), implicit
popover anchors, fixed/top-layer anchors, grid/flex order, tables, scroll
adjustment, position-area, anchor-center and position-try remain outside this
lane. Layout-time invalid used-value defaults do not implement computed-value
time invalidation or guarantee CSSOM serialization. Full min/max IACVT
coverage from inc-488 remains a required gate. Do not enable the preference
based on this implementation alone.

## Reference evidence and native acceptance

The new fixture `tests/wpt/tests/css/css-anchor-position/feather-anchor-layout-basic.html`
contains 23 testharness cases. Its unchanged fixture logic passed all 23 in
Chromium 144.0.7559.96 under a local test/assertion/cleanup adapter (WPT harness
scripts replaced for the offline reference run); uploaded blob SHA
`6ea6adec97230cad6ae45ec55a032b0a04d21dd0` matches the tested file. This
validates the expectations, not Feather. Three Rust unit tests cover geometry
and logical mapping, but were not executed. The authoring cloud environment
has no Rust toolchain or network checkout access.

Required native gate, using the repository's existing build/test workflow:

1. Build a release servoshell with the exact commit and run the layout crate
   tests, including the new anchor_positioning tests. Check formatting and
   lints. Do not assume a successful build from the draft.
2. Confirm the preference is on for the new fixture. Use the controlled
   feature-profile machinery (see #1037, #1080) with explicit binary, manifest
   and empty metadata root so directory overrides cannot contaminate results.
3. Run the new fixture and inspect direct-placeholder selection, coordinate
   origin (including padding), source name mutation and source removal.
   Repeat serial and parallel layout; add cases for target-only restyles,
   border-box changes, repeated resize, duplicate names, RTL, orthogonal
   writing modes, and nested absolute layout.
4. Run existing abspos, box sizing, writing modes, calc, flex/grid, tables,
   and anchor-position tests with the preference OFF as well as ON. Compare
   exact subtest identities and harness outcomes, never just total pass counts.
5. Specifically retest anchor-invalid-fallback, anchor-center-htb-vrl and
   anchor-scope-shadow-all. Record any remaining failures; retain the
   preference OFF until the missing implementation and regressions are closed.
6. Benchmark large non-anchor pages with the preference OFF and ON, and many
   anchored siblings. The feature-on full-relayout conservatism and repeated
   name searches require actual measurements before shipping.

Native compile, Rust unit tests, Feather WPT and performance acceptance:
**PENDING**. No release or compatibility-score claim.
