# inc-391: assigning `Animation.effect`

## Baseline

`Animation.effect` was mutable in script state, but the assignment procedure was a FIXME that only changed the object reference. The old effect's pending or compiled representation continued rendering and the replacement effect never entered the animation machinery.

Exact paused midpoint probe: pause a 1000ms opacity animation at 500ms on element `a`, then assign a reversed replacement effect targeting element `b`:

```text
a=0.5,b=1,same=true,state=paused,current=500
```

Correct behavior is `a=1,b=0.5`: the old effect must stop applying and the replacement must render at the preserved current time.

## Implementation

Implement the assignment mechanism:

- unregister the old effect and remove its pending or compiled animation representation;
- associate the replacement effect;
- when the animation has a resolved current time (running, paused, or finished), register the replacement immediately;
- preserve paused progress or re-anchor running playback at the existing current time.

Idle animations deliberately do not register until a later play/start-time operation.

This also strengthens ordinary cancellation cleanup: unregistering a script animation now removes its pending or compiled representation instead of only dropping the script-side registration pair.

## Validation

Exact release validation after the fix:

```text
a=1,b=0.5,same=true,state=paused,current=500
```

Regression validation for the previously implemented mutable `KeyframeEffect.target` path remains exact:

```text
targetMatch=true,a=1,b=0.5
```

