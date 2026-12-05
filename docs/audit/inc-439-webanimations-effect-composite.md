# Increment 439: Web Animations effect and keyframe composition

## Finding

`KeyframeEffect.composite` and keyframe-specific `composite` values were exposed and serialized,
but script-driven animation sampling discarded them. `ScriptAnimationInput` only carried offsets,
declarations, and timing data, and compilation always used replace composition. As a result,
`add` and `accumulate` behaved exactly like `replace`.

Servo's stylo keyframe compiler already implements the primitive composition operation for CSS
`animation-composition`: keyframe values can be composited with the underlying base style using
`Procedure::Add` or `Procedure::Accumulate`. The missing script-side mechanism was propagation of
Web Animations composite metadata into that compiler.

## Implementation

Script animation inputs now carry the effect-level composite operation and an optional composite
override for each keyframe. `auto` keyframe composition falls back to the effect operation, while
explicit keyframe operations override it. Compilation passes those values into stylo's existing
keyframe-composition path, so additive and accumulative keyframes are composited with the element's
underlying base style before interpolation.

## Validation

Baseline before implementation: real WPT
`web-animations/animation-model/combining-effects/effect-composition.html` was 0/17 passing. Exact
post-implementation release validation improved it to 10/17 passing. The remaining seven failures are
the documented lower-effect-stack cases (including transform variants and the final replacement-stack
case). Interface regression validation is exact: `KeyframeEffect/composite.html` 4/4,
`KeyframeEffect/constructor.html` 175/175, and `KeyframeEffect/setKeyframes.html` 80/80. Browser logs
had zero panics/criticals. Exact compile passed with `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo
check -p servo --test accessibility --features bundled_freetype`.

## Remaining limitations

- Composition is resolved against the element's base computed style when keyframes are compiled.
  It does not yet dynamically compose against independently animated values produced by lower
  effects in the effect stack.
- `iterationComposite` remains exposed but does not yet accumulate values across iterations.
- Non-additive property types necessarily fall back to replacement when stylo cannot perform the
  addition or accumulation procedure.
