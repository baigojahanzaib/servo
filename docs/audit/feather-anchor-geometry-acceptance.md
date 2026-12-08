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

- The direct fragment list is identified by the actual hoisted target's
  placeholder identity; eligible named candidates are searched in reverse order.
- A candidate is currently a direct in-flow, non-pseudo,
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

General acceptable-anchor selection (including nested descendants/ancestors,
previously laid out absolute anchors, full
tree/scope identity, fragmentation and transformed geometry), implicit
popover anchors, fixed/top-layer anchors, grid/flex order, tables, scroll
adjustment, general position-area and anchor-center resolution beyond the direct-sibling subset,
and position-try remain outside this lane. Layout-time invalid used-value defaults do not implement computed-value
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

## Follow-up: direct-sibling anchor-center alignment

The same draft now resolves an explicitly anchor-centered axis to the
default anchor's border-box midpoint relative to the containing block's
logical start. It feeds the center into the existing absolute axis solver,
zeros auto insets and margins on that axis, aligns the margin box rather
than the border box, and shifts within the inset-modified block when it
fits (otherwise uses the original block's overflow bounds). Without a
resolved default anchor the absolute alignment value falls back to center,
with ordinary inset and margin handling. This is still the initial named
preceding-sibling subset, not complete anchor-center or position-area.

- New WPT: `feather-anchor-center-alignment.html`, 17 reference cases:
  horizontal LTR/RTL, vertical-rl LTR/RTL, vertical-lr, both axes with auto
  margins, asymmetric margins, explicit inset limits, overflow, resize,
  name removal and restoration.
- The exact fixture passed 17/17 in Chromium 144.0.7559.96 with a local
  testharness assertion/cleanup adapter. Uploaded Git blob:
  `5673de911464d9e2f3fa09b763f5ac0032d938be`.
- One additional native Rust test exercises eight solver cases. It has
  not been compiled or executed. Run all four authored Rust tests and
  both new WPT files (40 cases total), plus existing anchor-center tests.
- Native acceptance must also check auto sizing, scrollable containing
  blocks, negative insets/margins, pseudo elements, non-absolute alignment,
  and unsupported/default anchor lookup. Keep the feature off. No native
  improvement or WPT percentage is claimed.

## Follow-up: position-area and later in-flow sibling selection

The resolver now considers both earlier and later eligible direct in-flow box
fragments from the original batch snapshot. It excludes already-laid-out
absolute boxes rather than introducing an unvalidated dependency ordering.
The common containing-block scope no longer blocks both sibling boxes; a
private source or query scope restricts only its listed dashed names (or all
names). These are local sibling checks, not a full DOM/shadow-tree scope model.

Position-area now uses Stylo's physical track conversion and border-box
geometry to select a real used containing rectangle. Percentage sizing and
insets use that region, default self-alignment comes from the selected tracks,
auto margins and insets resolve to zero, and default overflow adjustment
retains the original containing-block bounds. Changing the position-area
property requests layout rebuilding. Keep the original fragment coordinate
system for final placement. The source remains an eligible direct sibling.

The additional fixture `tests/wpt/tests/css/css-anchor-position/feather-anchor-area-and-selection.html`
passed 24/24 in Chromium 144.0.7559.96 using the offline assertion and cleanup
adapter. Its exact uploaded Git blob is
`26cde66fbb4f77c99a449b46574172bb72c4f742`. Cases cover physical/logical
areas, RTL/vertical writing, percentage dimensions/insets, overflow,
source resize, area mutation, later/duplicate anchors and name-specific scopes.
The draft has 64 authored/reference-qualified cases across three fixtures
and five authored Rust tests. The additional track unit test is not executed.

Native acceptance must include all three fixtures, original WPT area/overflow,
anchor-center, sizing/fallback and scope tests, feature-off regression tests,
serial/parallel parity and dependency/cache/performance measurements. The
latest known GitHub Actions failure was a startup_failure, not a compiler
result. No native pass, WPT gain, memory gain, crash fix, or feature enablement
is claimed. Full out-of-flow/nested selection, shadow-tree identity, implicit
anchors, scroll-adjusted geometry, CSSOM/IACVT, position-try and broader
position-area integration remain open. Do not merge or enable on reference
results alone.
