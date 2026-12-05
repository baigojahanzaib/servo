# inc-385: Web Animations `commitStyles()`

## Baseline

`Animation.commitStyles()` was specified but commented out of `Animation.webidl`, so the method was absent.

## Implementation

Expose `commitStyles()` and implement the ordinary element-target case by iterating the keyframe effect's parsed keyframe declarations, reading the target element's animated computed value for each declared property, and copying those values into the target element's inline style declaration. Cancelling the animation afterwards therefore preserves the committed rendering state.

Because the WebIDL operation receives no JS context in Servo's bindings, the implementation reconstructs the current runtime context while executing synchronously from script. This is sufficient for the synchronous DOM mutation path here, but is a local architectural compromise.

## Scope

Validated for ordinary animatable longhand keyframe properties (`opacity` and `transform`) on HTML elements. Shorthand expansion, custom properties, pseudo-element targets, and non-rendered/document targets are not separately validated; unsupported or empty computed values are skipped rather than serialized as empty declarations.

## Validation

Exact Linux release validation passed on an opacity/transform animation paused at 500ms of a 1000ms effect:

```text
done=yes,error=,inlineOpacity=0.5,afterCancelOpacity=0.5,
inlineTransform=matrix(1, 0, 0, 1, 50, 0),afterCancelTransform=matrix(1, 0, 0, 1, 50, 0)
```

Thus `commitStyles()` copied the animated half-way values into inline style, and cancelling the animation preserved them. The validation log had no panic, critical, or console error lines.
