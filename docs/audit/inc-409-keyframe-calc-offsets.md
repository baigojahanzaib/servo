# inc-409: calc() keyframe offsets

## Baseline

After the property-indexed keyframes implementation, the real WPT
`web-animations/interfaces/KeyframeEffect/setKeyframes.html` was 79/80. The
only failure was:

- `Keyframes can be replaced with a single keyframe sequence with a single calc() offset`

The input is `[{ offset: 'calc(0.5)', left: '10px' }]` and the expected
serialized keyframe offset is `0.5`.

## Mechanism

`BaseKeyframe.offset` was converted directly as WebIDL `double?`. Ordinary
ECMAScript numeric conversion turns the string `calc(0.5)` into NaN, so the
binding rejected it before keyframe processing could interpret it as a CSS
numeric calculation.

## Implementation

The internal `BaseKeyframe.offset` representation is now `any`, while the other
keyframe members retain their generated conversions. Keyframe processing manually
performs offset conversion:

1. null or undefined remains a missing offset;
2. ordinary WebIDL-like numeric conversion is applied first, preserving numbers,
   numeric strings, and object coercion behavior;
3. primitive strings that do not convert to finite numbers are parsed as CSS
   `<number>` values;
4. parse-time-resolvable calc expressions are accepted as offsets;
5. other values throw a TypeError before the effect's keyframes are modified.

## Validation

Exact release validation of the real WPT
`web-animations/interfaces/KeyframeEffect/setKeyframes.html` now reports
`Found 80 tests` / `80 Pass`, including the calc() offset case, all invalid
offset TypeError cases, and the immediate post-replacement style visibility
test. There was no panic in the validation log. The final one-subtest WPT
expectation file is removed.

Compile validation:
`SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

## Remaining scope

Property-indexed object-form offsets still use the existing scalar/array numeric
conversion path and do not yet accept calc strings. Parse-time-unresolved calc
expressions, percentage/sibling-index expressions, and CSS typed object model
offset values are outside this scoped fix.
