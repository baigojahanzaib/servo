# inc-363: Web Animations computed timing

## Status

Implemented and validated on Linux.

## Defect

`AnimationEffect.getComputedTiming()` returned placeholder `undefined` values for
`endTime`, `activeDuration`, `localTime`, `progress`, and `currentIteration`,
even when the animation timing state was known.

## Fix

Computed timing now follows the timing-model chain: active duration and end time
are calculated with the zero-duration multiplication guards; the associated
animation supplies local time and playback direction; phase and fill mode
produce active time; and overall progress, simple iteration progress, current
iteration index, playback direction, before flag, and effect easing produce the
final iteration progress. Animation end-time calculations now also clamp at zero
and handle zero-duration infinite iteration counts correctly.

## Exact validation

Probe output:

```text
static active=2500 end=4500 local=null progress=null iter=null | edge zi=0/0 inf=Infinity/Infinity | zero before=2 after=5 step=0 | live local=1150 progress=0.95 iter=1 end=2600 active=2500 fill=both duration=1000 state=paused
```

This covers static duration/delay arithmetic, zero-duration infinite-count and
infinite-count edge cases, zero-duration `iterationStart` before/after phase
indexes, step easing transformation, alternate-direction progress inversion,
paused local time, fill mode, and finite end/active duration. Exact compile
validation and the release shell build pass.
