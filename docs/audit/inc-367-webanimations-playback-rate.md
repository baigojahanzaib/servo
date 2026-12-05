# inc-367: Web Animations playback rate audit

## Status

Fixed for positive nonzero playback rates. Zero and negative rates remain
outside this mechanism and are documented below.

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

## Fix validation

The implementation scales compiled duration and active-interval delay by the
positive playback rate, preserves script current time when the rate changes,
and propagates the scaled values through both initial registration and
`updateTiming()`.

Rate 2:

```text
opacity=0.359177 current=179.588442 ratio=1.000000323 state=running
```

Rate 0.5:

```text
opacity=0.091587 current=45.7935065 ratio=0.999999858 state=running
```

A mid-animation change from rate 1 to rate 2 also preserves continuity and
renders the accelerated time correctly:

```text
opacity=0.801555 current=801.554631 ratio=1.000000460 state=running
```

The dynamic `updateTiming()` regression probe also still produces the expected
pre-midpoint magenta state:

```text
caret=rgb(255, 0, 255) current=741.478781 state=running
```

## Remaining scope

Zero and negative rates are not solved by duration scaling: zero needs
frozen-time semantics and negative rates need reverse-time iteration machinery.
They currently retain the historical rate-1 rendering behavior.
