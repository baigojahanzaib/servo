# inc-411: property-indexed and percentage keyframe calc offsets

## Baseline mechanism

Inc-409 made ordinary keyframe-object offsets accept numeric CSS `calc()`
strings, but property-indexed keyframes still converted `offset` through a
separate scalar/array path that only understood numbers and numeric strings.
The same conversion also rejected percentage-only math such as `calc(50%)`,
which Chromium resolves as a fraction of the keyframe offset range.

A Chrome control probe for property-indexed keyframes produced:

```text
array-calc=0.5:0.5,0.75:0.75
scalar-calc=0.5:0.5,null:1
math-functions=0.2:0.2,0.8:0.8
null-and-percent=null:0,0.5:0.5
mixed-type-invalid=TypeError
length-invalid=TypeError
ordinary-object=0.5:0.5,null:1
```

The mixed-number-plus-percentage and length cases are intentionally invalid:
keyframe offsets are dimensionless, and CSS type checking does not make a raw
number and a percentage mutually addable merely because both can represent an
offset.

## Implementation

Property-indexed scalar/array offsets now share the same conversion helper as
ordinary keyframe-object offsets. That helper still starts with WebIDL numeric
conversion (including numeric strings and object coercions). For remaining
strings it parses CSS math functions directly as calc trees, accepts a tree
resolving to either a unitless number or a percentage, and treats the resolved
percentage as its fraction of the 0..1 keyframe-offset range. Dimensioned and
mixed-incompatible expressions remain TypeErrors. Null entries remain missing
offsets so compute-missing-keyframe-offsets can distribute them.

The array path now propagates conversion and platform-object errors rather than
silently treating conversion failure as an absent offset. The constructor also
propagates `setKeyframes()` failures; it previously discarded the `Fallible`
result and left the newly constructed effect empty after invalid keyframes.

## Validation

Exact release validation of `/home/ubuntu/wltest/keyframe-object-calc-probe-v2.html` produced:

```text
array-calc=len2:0.5:0.5,0.75:0.75
scalar-calc=len2:0.5:0.5,null:1
math-functions=len2:0.20000000298023224:0.20000000298023224,0.800000011920929:0.800000011920929
null-and-percent=len2:null:0,0.5:0.5
mixed-type-invalid=ERR:TypeError
length-invalid=ERR:TypeError
ordinary-object=len2:0.5:0.5,null:1
```

The min/max serialization differs from Chrome only by ordinary f32 precision
(`0.20000000298023224` for 0.2 and `0.800000011920929` for 0.8). Both invalid
cases now throw TypeError because constructor-time `setKeyframes()` errors are
propagated.

Real WPT validation on the same release binary:

- `KeyframeEffect/setKeyframes.html`: 80/80 passing, matching the inc-409 regression baseline.
- `KeyframeEffect/constructor.html`: 170/175 passing. The five remaining failures are timing/easing-option semantics, not keyframe-offset processing.
- `processing-a-keyframes-argument-001.html`: 46/73 passing. Most remaining failures are the separate non-animatable-property access-order defect.
- `processing-a-keyframes-argument-002.html`: 5/7 passing. The two remaining failures are eager-versus-late easing validation semantics.

The three corresponding expectation files are reduced to the exact remaining
failures observed above. Compile validation:
`SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

## Remaining scope

CSS typed-object offsets, tree-counting functions such as `sibling-index()`,
and calc expressions requiring layout/contextual resolution remain outside this
scoped implementation. Timing/easing-option constructor failures, eager easing
validation ordering, and the non-animatable-property access-order defect are
separate remaining animation semantics. Multi-line same-track WebVTT overlap
avoidance is unrelated and remains open separately.
