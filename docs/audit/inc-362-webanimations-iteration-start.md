# inc-362: Web Animations iterationStart

## Status

Fixed for registered script animations and validated on Linux.

## Defect

`iterationStart` was stored only in the script-side timing object. Pending
`ScriptAnimationInput`s and compiled stylo animation entries always started at
iteration zero, so initial `iterationStart` values and dynamic `updateTiming()`
changes did not affect rendered animation progress.

## Fix

Script animation registration now carries the specified overall iteration start
into stylo. Finite compiled animations end at `iterationStart + iterations`, and
fractional iteration starts shift the compiled start time backwards so sampling
begins at the specified fractional position. Dynamic `updateTiming()` changes
propagate the integer and fractional iteration-start deltas to pending and
compiled entries. Paused and running seeks also preserve fractional iteration
start progress when converting timeline times back to compiled start times.

## Exact validation

Initial fixture: an opacity animation starts with `iterationStart: 0.5`. Before
the fix it sampled from iteration zero:

```text
opacity=0.154286 current=77.14 state=running
```

After the fix the same probe samples the fractional start position:

```text
opacity=0.683814 current=91.906835 state=running
```

Dynamic fixture: `iterationStart` is updated from `0.1` to `0.5` after 50ms.
Before the fix the rendered output ignored the update:

```text
opacity=0.285989 current=142.99 state=running
```

After the fix the same probe follows the updated start offset:

```text
opacity=0.778779 current=139.389517 state=running
```

The running-seek regression probe also still passes (`caret` green,
`state=running`, `current=525.628752`). Exact compile validation and the release
shell build pass.
