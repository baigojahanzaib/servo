# Increment 440: Web Animations iteration composition

## Finding

`KeyframeEffect.iterationComposite` was exposed but sampling always treated it as `replace`. The
focused interface test also exposed a more basic paused-seek defect: paused script animations stored
total multi-iteration progress, while stylo sampling clamped that value to the first iteration end.
A seek to 2.5 iterations therefore rendered the first iteration's end value rather than halfway
through the third iteration.

## Implementation

Paused total progress is now normalized when script updates the compiled animation: the current
iteration index is stored in stylo's iteration state and paused progress is stored in the
iteration-local form stylo already expects. Keyframe replacement preserves that iteration state when
recompiling an animation. Paused compiled mutations synchronously dirty the target node because no
animation ticker is armed for a fully paused document. Script animation inputs and compiled stylo
animations carry whether the
effect uses `iterationComposite: accumulate`. When iterations have completed, the sampled value is
accumulated with the directed iteration-end keyframe value using stylo's existing
`Procedure::Accumulate` count mechanism. Properties that cannot accumulate fall back to their
unreinforced sampled value.

## Validation

Exact release validation on Linux:

- `web-animations/interfaces/KeyframeEffect/iterationComposite.html`: **1/1 passing**. The dynamic
  replace/accumulate/re-accumulate test passes, so its stale expectation is removed.
- `web-animations/animation-model/keyframe-effects/effect-value-iteration-composite-operation.html`:
  **30/38 passing**. Additive length, percentage, color, number, shape, calc, opacity, transform,
  negative-end-value, and intrinsic-size cases now pass repeated multi-iteration seeks.
- Regression probes remain unchanged: constructor **175/175**, copy constructor **5/5**,
  `setKeyframes` **80/80**, and effect composition **10/17** with only the previously documented
  lower-effect-stack failures.
- Browser logs had no panic or critical failure during validation.

## Remaining limitations

- The remaining broad iteration-composite failures are outside this increment's core mechanism:
  first-iteration align-content keyword serialization, first-iteration mismatched/3D transform
  matrix serialization, dynamic-duration revalidation, and calc-size edge behavior.
- Iteration accumulation depends on the current compiled-direction model; alternate-direction and
  fractional `iterationStart` edge cases need dedicated validation.
- Accumulation uses the directed end keyframe for each property. Complex interpolation types whose
  animation value does not support accumulation necessarily fall back to replacement.
