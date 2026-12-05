# inc-386: WebVTT integer snap-to-lines cues

## Baseline

An explicit horizontal cue using `line:2 position:10%,line-left size:40% align:start` still rendered with the default bottom-centered caption layout:

```text
video box=12,138,640,360
cue box=254,399,156,42
```

## Implementation

Numeric snap-to-lines cues now use the horizontal size/position computation shared with percentage cues, while their vertical position follows the WebVTT line-box mechanism: the numeric line is rounded as specified, nonnegative lines are measured downward in first-line-height (`lh`) units, and negative lines are measured upward from the bottom of the video. Line alignment is intentionally not applied for snap-to-lines cues because the specification applies line alignment only when snap-to-lines is false.

`line:auto` retains the existing default flex caption layout. Vertical writing modes, overlap avoidance, multiple simultaneous tracks/cues, and exact measurement of the first line box rather than the CSS `lh` unit remain open scope.

The implementation exposed a prerequisite engine defect: Servo computes `lh` lengths as zero when `line-height` is `normal` because real normal line-height metrics are unavailable to style resolution. Exact direct probes: `top:2lh` computed `0px` under `line-height:normal`, but `83.483px` under explicit `line-height:1.15`. A speculative general font-metrics patch did not fix style-time font lookup and was reverted as an honest negative. The caption stylesheet therefore uses explicit `line-height:1.15`, making the first cue line box deterministic and visually close to the prior normal sans-serif metrics; fully fixing normal `lh` units remains a separate engine defect.

## Validation

Exact Linux release validation passed:

```text
line:2 cue: video box=12,138,640,360; cue box=76,221,156,42
percentage regression: video box=12,138,640,360; cue box=76,201,230,42
default regression: video box=12,138,640,360; cue box=182,400,299,42
```

The integer-line cue moved from the baseline bottom-centered `254,399` to the second snap line at `76,221`; horizontal `position:10%,line-left` is also honored. Percentage and default cues retain their established positions within one pixel.
