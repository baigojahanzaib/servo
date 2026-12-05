# inc-392: `KeyframeEffect` copy constructor

## Baseline

The Web Animations copy constructor was absent even though the WebIDL surface documents it as part of `KeyframeEffect`:

```text
error=TypeError:Not enough arguments to "KeyframeEffect.constructor".
```

## Implementation

Expose the spec constructor overload and copy the source effect's target, specified timing properties, and keyframes. Keyframe declarations are deep-copied declaration-by-declaration so later `setKeyframes()` mutation of the source cannot mutate the copy.

Effect-level composite operations and pseudo-element targets remain unimplemented in Servo generally; they are not observable through the existing constructor or accessors, so there is currently no additional state to copy for those missing features.

## Validation fixture

The exact fixture copies a two-iteration alternate 1000ms opacity effect, then reverses the source keyframes. The copy is paused at 250ms. Correct output requires both timing/target copying and deep keyframe copying:

```text
opacity=0.25,targetMatch=true,duration=1000,iterations=2,direction=alternate,fill=both
```

## Validation

Exact release validation:

```text
opacity=0.25,targetMatch=true,duration=1000,iterations=2,direction=alternate,fill=both
```

The adjacent replacement-effect regression remains exact:

```text
a=1,b=0.5,same=true,state=paused,current=500
```

