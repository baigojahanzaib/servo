# inc-505: CSS writing-mode decomposition audit (measurement piece)

**Status**: measurement audit, no implementation commitment. Ship/no-ship on the
implementation arc happens after review.

## Pref-gating state

Three stylo prefs, all driven by the single servo pref `layout_css_writing_mode_enabled`
(components/config/prefs.rs:148-160): `layout.css.writing-mode.enabled`,
`layout.css.writing-mode.sideways.enabled`, `layout.css.writing-mode.text-orientation.enabled`.
In servoshell the pref is experimental-only (ports/servoshell/prefs.rs:54,
EXPERIMENTAL_PREFS). The WPT harness runs with experimental prefs on — the css-writing-modes
suite executes with the property active.

## Probe evidence (artifact-clean, both pref states)

Probe: `writing-mode: vertical-rl` div, width 100px height 200px, Latin text.

- **Pref OFF**: property dropped at parse — layout fully horizontal, box dimensions
  interpreted physically, text horizontal. Fails silently: no vertical behavior at all.
- **Pref ON (`--enable-experimental`)**: machinery is *active* — line stacking direction
  changes, glyphs are placed for vertical flow — but rendering is broken: lines overlap,
  glyph positions wrong, text overflows the box. Not blank-page broken; wrong-geometry broken.

This is the critical finding: **the feature is partially implemented, not greenfield.**
The blank-render assumption behind the historical "upstream-scale" deferral does not hold.

## WPT mass (measured)

- css-writing-modes: ~430 test files (856 including refs), 699 ini files.
- 1/8-chunk measurement (test-wpt, release): file-level 43 PASS-expected + 22 PASS[expected
  FAIL] vs 74 FAIL-unexpected + 20 FAIL[expected PASS] + 4 TIMEOUT.
- Read: roughly a third to a half passes *today*; a large mass fails un-triaged; a meaningful
  slice of inis is stale-passing (22/160 in the chunk — the pref state or partial machinery
  already converted them and nobody removed the entries).

## Machinery inventory (new layout)

- **Logical/physical conversion layer: EXISTS.** geom.rs carries is_horizontal/is_vertical
  branching throughout (LogicalVec2/LogicalRect/LogicalSides convert against a writing mode);
  28 layout files reference writing_mode; flow/mod.rs alone has 20+ writing-mode-aware sites
  (to_physical_size, float/clear side resolution, placement). This is the expensive
  foundation and it is already built.
- **Stylo: full computed-value support** — writing-mode, text-orientation (including
  sideways), direction all parse and compute.
- **Inline/IFC: partially writing-mode-aware** (inline/mod.rs references writing mode for
  alignment container resolution), but glyph-level vertical layout is broken per the probe:
  line stacking, glyph positioning, and text-orientation application are the defect mass.
  gfx crate grep for text-orientation/vertical glyph handling: nothing found — the glyph
  orientation layer is the likely greenfield piece.
- **Taffy interaction**: taffy is writing-mode-agnostic (physical in/out); servo's
  integration converts. Crate limit: `grid_item.rs:71` — vertical text baselines TODO,
  same crate-blocked class as last-baseline. Grid/flex in vertical modes depend on servo's
  logical→physical mapping, not on taffy.
- **Deferred dependent mass**: the css-grid/flex/multicol vertical failure classes measured
  in inc-504/arc measurements (dominant ini mass in grid alignment, positioned-items, and
  multicol) all bottom out here.

## Impact ranking (user-facing)

1. **sideways-lr / sideways-rl** — rotated captions, chart labels, UI chrome. Small scope:
   no line-breaking complexity (single rotated line), no text-orientation mixing, glyph
   rotation is uniform. Plausibly shippable as an independent increment.
2. **vertical-rl / vertical-lr with text-orientation: mixed** — CJK vertical text. Full
   scope: vertical line breaking, glyph orientation per-script (upright CJK vs rotated
   Latin), baseline synthesis, the whole inline-axis transposition.
3. **text-orientation: upright/sideways variants** — orthogonal to (2), smaller.

## Honest implementable surface estimate

Unknowns that determine arc size, in dependency order:
1. Why glyph positioning breaks with the pref on (the probe overlap) — if this is one or
   two wrong-basis bugs in the IFC vertical path, the horizontal-adjacent mass converts fast;
   if the glyph run shaping lacks vertical support structurally, it is the greenfield piece.
2. How much of the 699-ini mass is vertical-glyph-layout (one root cause) vs box-layout
   transposition bugs (many independent defects) vs deferred-engine intersections.
3. The sideways-lr subset size — measurable cheaply by scoping the ini mass to
   sideways-only tests.

Arc shape if greenlit: phase 0 = dig the glyph-positioning root cause (small, decisive),
phase 1 = sideways-lr as independent conversion surface, phase 2 = full vertical-rl line
breaking + glyph orientation, phase 3 = the grid/flex/multicol dependent mass unlock.
Calibration impossible before phase 0 — the range is "weeks" either way but the distribution
is bimodal (small if root-caused to wrong-basis bugs, large if glyph shaping is greenfield).

## Recommendation

Run the phase-0 dig as a measurement continuation before committing to the arc: instrument
the probe case, root-cause the overlap, report whether vertical glyph shaping exists at all.
That single data point collapses the bimodal estimate.
