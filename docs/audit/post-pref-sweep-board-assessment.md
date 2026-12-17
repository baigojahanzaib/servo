# Post-pref-sweep conversion board assessment (inc-529 era)

Written 2025-12-17 during the inc-529 measurement window. Supersedes the
cost-ordering table in `stylo-fork-decision-input.md` for the items that
have since been banked or re-probed.

## Banked since the fork decision input

| lane | PR | verified conversion |
|---|---|---|
| corner-shape pref wiring | #1428 | **+757** (interpolation 478/478, computed 38/38) |
| font-size-adjust pref wiring | #1430 | **+492** (interpolation 0→406 in css-fonts) |
| calc-size degenerate keywords + MaxSize | #1426, #1427 | **+443** |
| calc-size numeric bases | #1424 | +170 |
| transform-box pref wiring | #1430 | +2 (reftests) |

Total verified in this stretch: **~+1,870 subtests**, all zero-regression
against the inc-528 oracle.

## What the pref sweep taught us

The hidden-feature pattern (complete stylo machinery dead behind an
unwired pref) is now **drained**: of the 93 unwired pref keys catalogued,
nearly all are gecko-internal, gate machinery that is itself incomplete,
or protect features whose tests were already passing through other paths
(e.g. `@property` was already live — wiring its pref yielded only +5).
Remaining unwired candidates (light-dark, nth-child-of, text-box) gate
tens of subtests each, not hundreds.

## The remaining multi-day board, honestly costed

| lane | failing mass | machinery state | cost estimate | ratio verdict |
|---|---|---|---|---|
| **calc-size keyword slice** (atomic) | ~1,900–2,000 | representation + compute + layout-resolution + animation coupling — indivisible | multi-day sustained dig | **best mass-per-effort** |
| css-mixins (`@function` / dashed functions) | ~620 | zero machinery; needs at-rule parse + CSSOM + computed-value-time evaluation with substitution — cascade-coupled like `var()` | multi-day | moderate |
| css-if | ~246 | zero machinery; resolution depends on element's own computed style — cyclic-cascade complexity | multi-day, cascade-invasive | weakest |
| corner logical family (`corner-block-start` etc.) | ~52 | needs per-corner border logical properties beyond corner-shape | unknown, machinery-dependent | small |
| stream-insertion phase 2 | ~200 | pushed unmerged on `devin/1797465702-stream-progressive`; blocked on inert-tree script-liveness security hole + pre-existing sanitizer img-drop bug | days | moderate, security-critical |
| typed-om (`computedStyleMap()`) | blocks ~30+ calc-size subtests and others | does not exist in servo at all | week-scale platform feature | architectural |

## Recommendation

The cheap-conversion era closed with the pref sweep. The board now consists
entirely of multi-day implementations. **calc-size's atomic dig remains the
best ratio** — exactly as the fork-decision input originally concluded;
the probe pass confirmed rather than overturned that ordering. It is the
recommended allocation for fresh-session capacity, starting from the
integration design in `stylo-fork-and-calc-size-plan.md`.
