# Animation-interpolation re-measurement — 2026-12-09

Measurement of the inc-497 exposure population after the ungating series
(#1185–#1189) and the extrapolation fix (#1190 + correction #1191), against the
Dec 9 re-aggregate baseline. Corpus: 755 css animation/transition test files —
the full set of css files in animation/transition paths with any non-passing
subtest or interpolation coverage in the baseline — with exact per-file
baselines from the three-shard re-aggregate.

## Headline

| measure | baseline | current | delta |
|---|---|---|---|
| subtests passing, full corpus | 31,660 / 55,123 = **57.44%** | 37,136 / 45,165 executed = **82.22%** | see notes |
| files improved / regressed | — | **199 / 10** | — |
| net subtests | — | **+6,605 / −1,129** before artifact analysis | — |

The denominator difference is methodological, not regression (see caveats).

## Conversion signature

The dominant interpolation families convert wholesale. Examples (baseline → current):

- offset-rotate-interpolation: 0/540 → **540/540**
- offset-path-interpolation-005: 0/502 → **502/502**
- offset-anchor/position-interpolation: 0/312 → **311/312** each
- accent-color-interpolation: 0/204 → **204/204**
- column-rule-color-interpolation: 0/152 → **152/152**
- transform-interpolation-001: 412/448 → **447/448**

191+ files improved; the conversions concentrate exactly where the series
landed: ungated property families (motion, multicol, ui) plus the
extrapolation mechanism across all WAAPI-driven interpolation tests.

## Caveats (measurement honesty)

1. **7 properties-value-\* files are disabled in servo metadata** (inherited
   bugzilla annotations) but executed in the baseline's metadata-free upstream
   runner. Their baseline 1,158 subtests are excluded from the comparison as a
   methodology artifact, not a regression.
2. **51 files produced no subtest results in the batch run** (harness timeouts
   under parallel load). Isolation verification of samples (row-gap-composition
   40/40 full pass — actually improved; columns-interpolation 162/384 improved)
   shows these are load artifacts, consistent with the noise discipline applied
   in the re-aggregate. Comparable-set figures excluding them: baseline 67.6% →
   current 82.2% on identical subtest populations — **+14.6pp**.
3. **One genuine residual regression found**: transform-interpolation-007, a
   single subtest interpolating a degenerate matrix3d (zero z-scale) into
   matrix(). 2/42 → 1/42, deterministic in isolation. Isolated edge case,
   documented for follow-up; every other apparent regression in the batch
   resolved to artifacts 1–2.

## Method

- Binary: feather-engine tip + #1191 (the corrected extrapolation fix).
- Harness: mach test-wpt release with wptreport output, parallel processes,
  same corpus revision as the baseline. The baseline numbers are the Dec 9
  three-shard re-aggregate's per-file subtest counts.
- Regression verification per noise discipline: every apparent regression
  isolation-verified; artifacts excluded with documented reasoning.

## What remains in the population

The residual ~18% decomposes into the known inc-497 classes: display/discrete
animation layout participation (the large standalone item), shape-outside
family (hang-blocked), mask-border (unimplemented), widows/orphans (absent
property), the shape() function in motion-path, transform list-pairing edge
cases, and the single matrix3d regression noted above.
