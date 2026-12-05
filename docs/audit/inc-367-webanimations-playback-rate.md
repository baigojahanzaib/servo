# inc-367: Web Animations playback rate audit

## Status

Defect confirmed on Linux. No production fix is included in this audit.

## Finding

Script-side `playbackRate` advances `Animation.currentTime` at the requested
rate, but the compiled stylo animation continues sampling at rate 1. Rendered
progress therefore diverges from the Web Animations clock.

## Exact validation

Fixture: a 500ms linear opacity ramp is set to `playbackRate = 2` immediately
after creation, then sampled while running.

```text
opacity=0.193307 current=193.307162 ratio=0.49999958 state=running
```

Here `ratio` is `opacity * 500 / currentTime`. Correct rendering would keep it
near 1.0. The measured 0.5 exactly matches the rate-2 divergence: script time
has advanced twice as fast as real time, while rendered opacity has advanced
only at real-time speed.

## Implementation note

Positive nonzero rates can be represented in the current forward-time stylo
model by scaling the compiled iteration duration to `duration / rate` and the
active-interval start delay to `delay / rate`. Dynamic rate changes must also
preserve the script current time and re-anchor the compiled start. That model
does not solve zero or negative rates: zero needs frozen-time semantics and
negative rates need reverse-time iteration machinery. `updateTiming()` must not
accidentally overwrite a rate-scaled compiled duration with the unscaled effect
duration.
