# inc-394: computed keyframe offsets

## Baseline

The real WPT page `web-animations/interfaces/KeyframeEffect/setKeyframes.html` reported 80 tests with only 17 passes. The dominant first failure was not replacement propagation: computed keyframe objects omitted `computedOffset` entirely for unspecified offsets. For example the first property-indexed case expected keys:

```text
composite,computedOffset,easing,left,offset
```

but produced:

```text
composite,easing,left,offset
```

## Mechanism

Script-animation compilation already distributed missing offsets into the temporary stylo steps, but `KeyframeEffect.getKeyframes()` serialized the original nullable keyframe offset as `computedOffset`. It never applied the Web Animations “compute missing keyframe offsets” procedure to the exposed objects.

The compilation path also computed offsets after dropping declaration-empty frames. Empty frames still participate in offset spacing, so that ordering could produce incorrect rendered timing as well as incorrect serialization.

A related parser defect treated a scalar property-indexed `offset` as if it applied to every generated frame. Per specification, scalar and single-sequence offset values are a one-item sequence assigned positionally; only the first processed keyframe receives that explicit offset.

## Implementation

`compute_missing_keyframe_offsets` is now shared by serialization and script-animation compilation. It implements the specified first-zero/last-one behavior and evenly distributes null interior offsets between specified neighbors. Compilation computes offsets across the complete keyframe list before dropping declaration-empty frames, preserving their spacing effect.

Property-indexed scalar offsets are assigned only positionally rather than being copied onto every generated frame.

## Validation

Exact release validation passes. The focused serialization probe changed as follows:

```text
three unspecified offsets:      null/null/null -> 0/0.5/1
scalar explicit offset 0.5:     copied to all -> first 0.5, then 0.75/1
single unspecified keyframe:    null -> 1
interior null after 0 before .5: null -> 0.25
```

The complete focused output also confirms `computedOffset` is present on every generated frame. The dynamic rendering regression remains exact:

```text
opacity=0.75 current=250 state=paused
```

The copy-constructor WPT regression also remains 5/5 passing. The real WPT page `web-animations/interfaces/KeyframeEffect/setKeyframes.html` improved from 17 passes / 63 failures to 49 passes / 31 failures (`Harness status: OK`, 80 tests). The first remaining failure is independent per-property value placement: a two-value property is incorrectly present on the middle frame of a three-frame union instead of being distributed only to the first and last property-specific keyframes.

## Remaining scope

This does not fully implement property-indexed keyframe processing. Independent per-property offset unioning, sorting/merging, cyclic easing/composite expansion, invalid-easing rejection, custom-property serialization, and complete loosely-sorted/range validation remain open. Those are separate parser semantics exposed by the same WPT file.
