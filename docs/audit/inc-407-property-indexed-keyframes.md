# inc-407: property-indexed keyframes

## Baseline

After computed keyframe offsets were fixed in inc-394, the real WPT page `web-animations/interfaces/KeyframeEffect/setKeyframes.html` reported 49 passes and 31 failures out of 80 tests. The first remaining failure was independent property expansion: with `left` given three values and `top` given two values, `top` was incorrectly clamped onto the middle frame instead of appearing only on the first and last property-specific keyframes.

## Mechanism

Servo treated property-indexed keyframes as a rectangular table: the longest property value sequence determined the number of frames, single values were copied across every frame, and shorter sequences were clamped onto trailing frames. The specification instead expands each property independently, computes missing offsets within that property's own sequence, concatenates all property-specific keyframes, sorts them by computed offset, and merges keyframes with equal computed offsets.

The implementation also ignored property-indexed `easing` and `composite` members, did not validate invalid or unused easings, omitted custom properties, and did not implement positional assignment and validation of explicit offsets.

## Implementation

Property-indexed keyframes now expand each property independently with evenly distributed per-property computed offsets. The expanded frames are stable-sorted by computed offset and adjacent equal-offset frames are merged before explicit offsets are assigned positionally.

Explicit offsets are validated for finite range and loosely sorted order. Easings and composite operations are cyclically assigned as specified; invalid values are rejected, including invalid easings in the unused part of an easing list. Invalid property values are discarded while their keyframes continue to participate in spacing.

Custom properties are recognized in keyframe input and serialized with their exact `--name` spelling in `getKeyframes()` output. Sequence-form keyframes now also validate and canonicalize their easing strings, so aliases such as `step-end` serialize in canonical `steps(1)` form.

`setKeyframes()` is now correctly exposed as a throwing WebIDL operation, allowing parser TypeErrors to propagate instead of being swallowed by a non-throwing binding. Keyframe replacement also dirties the target synchronously so an immediate `getComputedStyle()` flush observes replacement keyframes rather than waiting for the next animation tick.

## Validation

Fresh exact release validation of `web-animations/interfaces/KeyframeEffect/setKeyframes.html` improved from the post-inc-394 baseline of 49 passes / 31 failures to 79 passes / 1 failure (`Harness status: OK`, 80 tests). The same run validates throwing behavior for invalid offsets, easings, and composite values; canonical `steps(1)` serialization; custom properties; cyclic easing/composite expansion; independent per-property value placement; and immediate style visibility after `setKeyframes()`.

The only remaining failure is the single calc() keyframe offset case. The WPT expectation file is reduced to that one failure.

## Remaining scope

This does not implement effect-level composite operations, pseudo-element targets, calc() keyframe offsets, or complete WebIDL conversion edge cases for exotic iterable objects. Those are separate Web Animations defects.
