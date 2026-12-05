# inc-387: KeyframeEffect target mutation

## Baseline

`KeyframeEffect.target` was commented out of the WebIDL, so script could neither inspect nor replace an effect target.

## Implementation

Expose the target accessor. Replacing a target updates the effect target and re-registers any associated script animation through the same replacement path used for keyframe replacement, which removes stale pending/compiled animation state before registering against the new target while preserving playback timing.

Pseudo-element targets remain unimplemented. Target replacement uses the existing script-animation replacement machinery rather than modeling a fully independent effect-target migration algorithm.

## Validation

Exact Linux release validation passed. A paused 500ms/1000ms opacity animation was retargeted from element `a` to element `b`:

```text
done=yes,targetMatch=true,a=1,b=0.5
```

Thus the accessor reflects the new target, the old target's animated opacity is removed, and the new target renders the preserved paused animation progress. The validation log had no panic, critical, or console-error lines.
