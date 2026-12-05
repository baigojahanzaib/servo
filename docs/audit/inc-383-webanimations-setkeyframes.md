# inc-383: Web Animations `setKeyframes()`

Source inspection pinned a representation-stagnation defect:
`KeyframeEffect.setKeyframes()` only replaced the script-side keyframe list.
Pending stylo inputs retained the old declaration blocks, and compiled stylo
entries could not be replaced by pushing another input because compilation
intentionally skips an input when an entry with the same script-animation name
already exists. Rendering therefore continued sampling the original keyframes
even though script keyframes had been replaced.

The implementation removes the old pending/compiled representation, preserves
its timeline start and paused progress, and re-registers the replacement
keyframes through the normal resolver-backed compilation path.

Exact Linux release validation replaced a paused opacity animation's keyframes
at 250ms of a 1000ms linear effect from 0→1 to 1→0. Both the already-compiled
path and the still-pending-input path now render the replacement backwards
value while preserving script time and pause state:

```text
compiled path: opacity=0.75 current=250 state=paused
pending-input path: opacity=0.75 current=250 state=paused
```

No panic or critical was emitted. Duplicate re-registration before the first
compile and finished-animation event edge cases remain outside this scoped
validation.
