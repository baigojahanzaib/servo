# inc-364: Web Animations start time

## Status

Fixed for the core resolved/unresolved start-time path and validated on Linux.

## Defect

Assigning `animation.startTime` updated only the script-side field. A resolved
start time did not register the animation for sampling or update its compiled
stylo start, so script state reported `running` while the rendered style never
animated. Clearing the start time also failed to preserve the current time as a
held paused position.

## Fix

Resolved start times now clear the hold/finished/pending state, register the
effect with the animation manager, and translate the resulting current time into
the compiled animation start. Unresolved start times snapshot the current time
as the hold time, update the compiled paused snapshot, and leave the animation
registered as paused.

## Exact validation

Before the fix, assigning a resolved start time produced running script state
but no rendered animation:

```text
opacity=1 current=23.002309 state=running start=115.419963
```

After the fix, the same probe renders progress matching the animation current
time (`89.2ms` of a 500ms linear opacity ramp):

```text
opacity=0.178435 current=89.217654 state=running start=98.483959
```

Clearing the start time freezes the animation at its held position:

```text
opacity=0.108744 current=54.372134 state=paused start=null
```

Exact compile validation and the release shell build pass.
