# inc-361: dynamic Web Animations timing updates

## Status

Fixed for registered script animations and validated on Linux.

## Defect

`AnimationEffect.updateTiming()` updated only the script-side timing object.
Pending `ScriptAnimationInput`s and already-compiled stylo animation entries kept
the original duration, delay, iteration count, fill mode, direction, and easing,
so rendered output continued using stale timing.

## Fix

Successful timing updates now propagate to the matching pending or compiled script
animation. Active-interval starts are shifted by the delay delta, finite iteration
limits update while preserving the current iteration, and compiled keyframe easing
is updated uniformly for script-driven animations.

## Exact validation

Fixture: a 500ms caret-color animation is updated to 2000ms after 100ms, then
sampled at 750ms.

Before the fix, the compiled entry still used the original 500ms duration and had
reached the final keyframe:

```text
caret=rgb(0, 255, 0) current=252.17 state=running
```

After the fix, the same probe remains before the 2000ms midpoint:

```text
caret=rgb(255, 0, 255) current=734.89 state=running
```

The existing running-seek regression probe also still passes (`caret` green,
`state=running`). Exact compile validation and the release shell build pass.
