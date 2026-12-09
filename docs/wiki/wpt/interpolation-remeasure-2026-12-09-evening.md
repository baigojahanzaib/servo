# Animation-interpolation re-measurement, evening update — 2026-12-09

Re-measurement of the same 755-file exposure population after the day's second
implementation series landed: discrete display animation (#1193, #1194),
widows/orphans (#1195), mask-border (#1196), and the shape() enablement
(#1197). Same corpus, same harness, same per-file baselines as the morning
measurement — see interpolation-remeasure-2026-12-09.md for methodology.

## Headline

| measure | Dec 9 aggregate baseline | morning | evening | 
|---|---|---|---|
| subtests passing | 31,660 / 55,123 = **57.44%** | **82.22%** | 42,306 / 49,629 executed = **85.24%** |
| files improved vs baseline | — | 199 | **220** |
| full-pass conversions (>50 subtests) | — | — | **105 files** |

The exposure population moved **57.44% → 85.24% in one day** across the two
implementation series. The morning→evening delta (+3.0pp, ~5,170 subtests) is
the second series: display animation, widows/orphans, mask-border, shape().

## Conversion signature of the evening series

- clip-path-interpolation-shape: 0/692 → **686/692** (shape() enablement)
- offset-path-interpolation-008: 0/614 → **609/614**
- mask-border-width-interpolation: 0/558 → **557/558** (mask-border)
- shape-outside-shape-interpolation: 0/546 → **544/546** — notably the
  cross-form path()↔shape() conversion machinery already present in stylo
  works once parsing is enabled; the feared 162-subtest machinery item
  dissolved to 2 residual subtests
- mask-border-slice-interpolation: 0/434 → **434/434**
- shape-outside-path-interpolation: 0/478 → **477/478**
- widows-interpolation: 0/192 → **192/192**, orphans 0/120 → 116/120
- display-interpolation: → **42/42**, display-interpolation-none → **25/25**
  (discrete display animation, both drivers)

## Caveats (same analysis as morning, re-verified)

1. **7 properties-value-\* files SKIP** — disabled in inherited metadata, ran
   in the baseline's metadata-free runner. Methodology artifact, not
   regression (file status verified SKIP in the report).
2. **transform-interpolation-007**: the single degenerate-matrix3d subtest
   remains the one genuine residual regression (2/42 → 1/42), deterministic,
   documented in the morning analysis — unchanged.
3. shape-outside-shape-interpolation and shape-outside-interpolation file-level
   harness finalization issues are pre-existing (verified against the archived
   pre-window binary) and do not affect subtest reporting.

## Method

- Binary: built from the #1197 branch tip — a single clean commit on the
  feather-engine tip, tree-identical to the post-merge state.
- Harness: mach test-wpt release, 755 files in one invocation, wptreport.
- Comparison: exact per-file baselines from the Dec 9 three-shard
  re-aggregate; artifact classes handled per the morning analysis.
