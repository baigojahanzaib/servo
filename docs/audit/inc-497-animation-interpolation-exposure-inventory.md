# inc-497: Animation-interpolation exposure inventory — the implementation worklist

Date: 2026-12-09. Source: WPT re-aggregate shards 1+2 vs Dec 6 baseline (see `analysis-notes.md` in `wltest/full-wpt-2026-12-09`).

## Background

The transitions/animations fix series (#1112/#1113/#1115/#1118) converted vacuous passes into real exercise of the interpolation machinery: baseline's full passes on interpolation tests were artifacts of animations not ticking. The re-aggregate measures 16,159 failing subtests across 207 css animation/interpolation test files. Failures are identical across the css-transitions and web-animations driver paths (5,918 vs 4,516 with heavy overlap), so the gaps are in the shared value-interpolation machinery, not the drivers.

This document decomposes the exposure into the four root causes that account for essentially all of it, in priority order. Each is a separable implementation item.

## Root cause 1 — unsupported properties (largest, ~60% of failing subtests)

The numerically dominant "interpolation failures" are properties servo does not implement *statically* — they fail their own parsing/computed-value tests independent of any animation:

| property family | interpolation fails | static support evidence |
|---|---|---|
| offset-path | 2,214 | offset-path-parsing-valid **0/70** |
| shape-outside | 1,944 | shape-outside-computed **0/32**, shape-valid 0/12 |
| mask-border-* (width/slice/source/outset) | ~1,900 | mask-border not implemented |
| offset-rotate/position/anchor | ~1,000 | offset-rotate-parsing-valid 0/7, offset-anchor-computed 0/14 |
| column-rule-width/columns | ~650 | column-rule-width-valid 0/5 |
| row-rule-color, fit-tolerance, zoom, text-size-adjust, widows, accent-color | ~1,300 | all fail static parsing/computed tests |

Worklist item: **property implementation, not animation**. css-motion (offset-*), css-shapes (shape-outside), mask-border, multicol rule properties, css-size-adjust. Once the property computes, the generic `Animate`/`ToAnimatedValue` derive machinery covers most interpolation for free — these are the highest-yield conformance items in the cluster because they also fix the non-animated test files.

## Root cause 2 — extrapolation clamped instead of computed (~25%)

For supported properties, failures concentrate overwhelmingly at progress **-1 and 2** — outside [0,1]. In-range samples (0.25/0.5/0.75) pass. Examples:

- `rotate 100deg→180deg at (-1) should be 20deg`
- `translate -100px→100px at (-1) should be -300px`
- `perspective(400px)→perspective(500px) at (2) should be perspective(666.67px)`

Per CSS/web-animations spec, interpolation between keyframe segment endpoints must extrapolate linearly outside the segment. Servo clamps at multiple levels:

- `components/script/dom/animations/animation.rs:1605` — overall progress `.clamp(0.0, 1.0)`
- `vendor/stylo/style/servo/animation.rs:1087` — "Progress clamped to the current iteration [0.0, 1.0]"
- `vendor/stylo/style/servo/animation.rs:1101` — easing output `.clamp(0.0, 1.0)` ("Overshooting cubic-bezier outputs are clamped to the keyframe range" — the comment acknowledges the behavior; the spec requires unclamped overshoot except for step easings)
- keyframe segment boundary handling pins endpoints instead of extrapolating through the nearest segment

Worklist item: **implement extrapolation in the interpolation pipeline**. Moderate size, well-scoped, purely mechanical once the correct layering is chosen: iteration progress clamps are correct per spec at the *iteration* level; the fix is at the *keyframe segment* level — samples outside the outermost segments must extrapolate from the two nearest keyframes rather than pin. The easing-output clamp is separately non-conformant (cubic-bezier overshoot is legitimate).

## Root cause 3 — discrete animation / transition-behavior missing (~11%)

1,723 failing subtests explicitly name `transition-behavior:allow-discrete` or discrete animation semantics, dominated by:

- `display` interpolation (display-interpolation.html, 34/file) — discrete animation of display is the core of modern entry/exit animations
- `position-area` (42/file), `background-image` url cross-fades, overlay, visibility-flavored cases

Discrete animation requires: (a) the `transition-behavior` property parsing/computing, (b) the discrete animation type (flip at 50% progress or per `transition-behavior`), (c) interpolation fallback — when continuous interpolation is impossible, discrete must be used instead of not animating at all.

Worklist item: **discrete animation type + transition-behavior**. Independently valuable — it's the highest-visibility missing feature for real-world UI animation.

## Root cause 4 — transform-specific interpolation defects (small)

- `perspective()` interpolation (7+ cases) — perspective not interpolated as a transform list item
- mismatched transform-list pairing: `skewX(10rad) perspective(400px)` → `skewX(20rad) perspective(500px)` — list item correspondence/padding wrong
- rotate3d angle extrapolation, rotate angle-direction wrap (30deg→330deg shortest-path semantics)

Worklist item: **transform list interpolation correctness** in `vendor/stylo/style/values/animated/transform.rs`.

## Recommended sequencing

1. **Extrapolation fix (cause 2)** — best ratio: single mechanism, recovers the most subtests per hour, affects every animatable property. Est. small-medium.
2. **Discrete animation (cause 3)** — feature-visible, unlocks entry/exit animation patterns real sites use. Est. medium.
3. **Transform-list correctness (cause 4)** — contained. Est. small.
4. **Property implementations (cause 1)** — biggest total yield but each is its own feature project (css-motion is the largest single prize at ~3,200 subtests across offset-*); schedule per property family, ordered by static-test impact since they fix non-animation files too.

## Validation method

For each item: run the relevant interpolation test file with the correct-invocation harness (`python3 tests/wpt/tests/wpt run --install-fonts ...`, NOT `./mach test-wpt` — the latter produces false timeouts), compare subtest counts against the figures in this document, then metadata regen. Note in-tree `.ini` metadata already expects most of these failures — improvements surface as unexpected-pass conversions.

## Addendum — extrapolation mechanism precisely located (validation dig)

The interpolation pipeline in `vendor/stylo/style/servo/animation.rs` is more correct than expected: `progress_between_keyframes` is computed unclamped and per-property keyframe search exists. The failure is in **keyframe pair selection**, not the math:

- WPT interpolation tests sample outside [0,1] by using keyframes at fractional offsets (e.g. 0.25/0.75) and sampling at progress 0 or 1 — requiring extrapolation from the nearest keyframe pair.
- When progress falls before the first keyframe containing a property (or after the last), the current selection yields prev==next keyframe → early-return pins the single keyframe's value (line ~1165-1171, "Prevent division by zero" path), or the "not started yet"/"finished animating" branches skip/pin.
- Fix shape: when no bracketing pair exists, select the nearest two keyframes containing the property in the direction of the sample and let `progress_between_keyframes` go negative or >1. `calculate_value` and the per-keyframe easing application must then handle out-of-range input per css-easing spec (extrapolate linearly along endpoint tangents — the current "clamped to keyframe range" comment at line ~1094 acknowledges non-conformance).
- Separately confirmed non-conformant: cubic-bezier output clamping (legitimate overshoot is spec-correct for in-segment samples).

This validation makes cause-2 a precisely-scoped implementation item: ~1 function's selection logic plus easing extrapolation, with the WPT interpolation files as direct validation.

## Addendum 2 — cause-3 sharpening: transition-behavior parses, only wiring missing

`transition-behavior` parsing already passes 28/28 — the property computes. The behavior test (css-transitions/transition-behavior.html) is 1/6: the parsed value is not wired into the transition machinery. Cause-3 is therefore smaller than feared: no parsing work, only (a) discrete animation-type support in the transition/animation pipeline and (b) fallback-to-discrete when continuous interpolation fails.
