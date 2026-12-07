# Targeted WPT delta — 2026-12-07

Targeted remeasurement of the directories touched by the 2026-12-07 merged
editing/SVG/MathML/DOM-parsing batch. `css/css-anchor-position` is the control
because it was not part of that batch.

## Headline comparison

The primary comparison below is the **same-subtest intersection**: only subtest
instances reported in both runs are counted. This is the cleaner signal because
editing has many crash-cascade artifacts where a crashed harness reports none of
that file's generated subtests.

| Directory | Before | After | Delta |
| --- | ---: | ---: | ---: |
| `/editing` | 68.7993% (30,152/43,826) | 69.6299% (30,516/43,826) | **+0.8306 pp** |
| `/svg` | 39.1421% (5,557/14,197) | 39.2829% (5,577/14,197) | **+0.1408 pp** |
| `/mathml` | 20.4423% (832/4,070) | 20.3686% (829/4,070) | **-0.0737 pp** |
| `/domparsing` | 21.2936% (800/3,757) | 21.3202% (801/3,757) | **+0.0266 pp** |
| `/css/css-anchor-position` control | 14.2771% (1,895/13,273) | 14.2771% (1,895/13,273) | **0.0000 pp** |

The exact zero control delta supports the measurement being stable for
comparable completed subtests. The small negative MathML intersection delta is
three individual subtests and is not enough evidence to attribute a regression,
particularly because the baseline was cross-platform and font-dependent MathML
metrics are platform-sensitive.

## Raw reported rates

These are the direct per-directory rates from the reports, using the same
counting rule as the full-run aggregate. They are **not** the preferred impact
measure: crash artifacts change denominators substantially, especially in
`/editing`.

| Directory | Before | After | Raw delta |
| --- | ---: | ---: | ---: |
| `/editing` | 74.4101% (44,527/59,840) | 72.2665% (36,100/49,954) | -2.1436 pp |
| `/svg` | 39.1421% (5,557/14,197) | 39.3300% (5,588/14,208) | +0.1879 pp |
| `/mathml` | 20.9858% (860/4,098) | 20.3535% (829/4,073) | -0.6323 pp |
| `/domparsing` | 21.2936% (800/3,757) | 21.3411% (802/3,758) | +0.0475 pp |
| `/css/css-anchor-position` control | 14.2771% (1,895/13,273) | 14.2771% (1,895/13,273) | 0.0000 pp |

In `/editing`, the before run had 89 harness `CRASH` results and the after run
had 98. Crashed generated-test files can omit up to 1,000 subtest rows each, so
raw rates move mostly with crash placement rather than with engine behavior.
The intersection table avoids comparing those holes as if they were real test
outcomes.

## New regression-test coverage in the after run

Several merged PRs added focused WPT files that were absent from the baseline
reports, so they are excluded from the same-subtest intersection:

- `/svg/struct/scripted/SVGSVGElement-getElementById.html`: 4/4 passing
- `/svg/struct/scripted/SVGSVGElement-geometry-factories.html`: 3/3 passing
- `/svg/layout/svg-viewbox-intrinsic-size-mutation.html`: 4/4 passing
- `/domparsing/XMLSerializer-void-element-children.html`: 1/1 passing
- `/mathml/relations/css-styling/displaystyle-attribute-mutation.html`: 0/3 under
  the default upstream runner preferences; `mathml_core_enabled` remains false
  by default, while the focused PR validation explicitly enabled MathML and
  passed 3/3.

## Measurement identity and caveats

- Before: the validated 2026-12-05/06 three-shard aggregate at engine commit
  `62ae22c7a4b24482454532a74172f1739f00382f` (`FINAL.md`).
- After: current `feather-engine` tip intended as
  `2ab558035ae9787f7818c326ae003126a02d7578` (through servo#1070), run on Linux
  x86_64 before any subsequent animation-work builds.
- Runner semantics: upstream `wpt run servo`, locally generated upstream
  manifest, `--processes=12`, headless, no Servo expectation metadata, no
  timeout multiplier, matching `SHARDS.md`.
- After run wall-clock report span: 19.29 minutes; runner exit status 0;
  3,782 unique test results.
- The before baseline is cross-platform (Linux/macOS/Windows shards), while the
  after measurement is Linux-only. This is therefore a directional impact
  measurement, not a strict same-platform attribution.
- The report's embedded `browser_version` string is `Servo 0.9.0-884f96c8b9b`;
  build metadata lagged the final merge commit in the incremental build. The
  copied binary was behaviorally verified afterward as containing servo#1070:
  `/web-animations/timing-model/animations/finishing-an-animation.html` passes
  21/21 with zero unexpected results.

## Artifacts

- Raw after report (gzip): <https://app.devin.ai/attachments/c9e576de-6049-48cd-822a-c23c084c55f0/current-wptreport.json.gz>
- Before per-directory extraction: <https://app.devin.ai/attachments/2d85c3b0-8570-4f39-a021-e5abd9035f14/baseline-dirs.clean.json>
- After per-directory extraction: <https://app.devin.ai/attachments/3ba74d72-e1c5-415c-8e7f-bf8eb3ee5b45/current-dirs.clean.json>
- Normalized comparison data: <https://app.devin.ai/attachments/4fbf0dee-cd69-45ba-8b2f-95c234c4cb41/normalized-dirs.json>
- Comparison script: <https://app.devin.ai/attachments/543e1b0c-ced7-4c1e-a416-f469860b65fd/compare_dirs.py>
