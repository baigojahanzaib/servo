# inc-422: Web Animations keyframe property access order and filtering

## Baseline defect

Keyframe processing accessed properties before deciding whether they were valid
animation properties. The controlled getter-count probe
`/home/ubuntu/wltest/keyframe-access-probe.html` showed the defect before this
change:

```text
indexed-animation=1
seq-animation=0
indexed-float=1
seq-float=1
indexed-font-size=1
seq-font-size=0
indexed-unsupportedProperty=1
seq-unsupportedProperty=0
indexed-opacity=1
seq-opacity=1
order=opacity,transform,left
```

Thus property-indexed keyframes ran getters for unsupported and non-animatable
properties. Both forms also incorrectly treated raw `float` as the CSS float
property, even though the keyframe IDL representation is `cssFloat`; raw dashed
names such as `font-size` are likewise not valid keyframe IDL property names.
Animatable properties were read in object insertion order rather than sorted
order, and an exception thrown by an animatable-property getter in a keyframe
sequence was swallowed.

## Implementation

Own string property keys are now collected once without running getters,
converted to names, filtered, and only then read. Non-animatable and unsupported
properties are discarded before access in both keyframe forms. Property access
uses the required ordering: keyframe base members are ordered as `composite`,
`easing`, then `offset`, followed by animation properties sorted by Unicode
codepoint order.

Getter failure for a property selected for processing now propagates the pending
JavaScript exception instead of skipping the declaration. The reverse CSS-to-IDL
property-name conversion now special-cases the CSS `float` property as
`cssFloat`, so raw `float` is rejected while correct `cssFloat` input remains
accepted.

The implementation keeps the `IdVector` alive while processing the snapshot of
keys. That avoids returning unrooted SpiderMonkey property keys across getter
callbacks, which may run arbitrary script and trigger GC.

## Validation

Compile validation:
`SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

The exact real WPT validation on release Feather is:

```text
processing-a-keyframes-argument-001.html: Found 73 tests / 73 Pass
```

All previously expected failures in that test are fixed, so its expectation file
is removed. The adjacent easing-order regression test remains unchanged at the
previously documented result:

```text
processing-a-keyframes-argument-002.html: Found 7 tests / 5 Pass / 2 Fail
```

The remaining two failures are the separate invalid-easing validation-order
cluster: keyframe-sequence processing throws before reading later keyframes.

The controlled getter probe matches Chrome exactly after the final rebuild:

```text
indexed-animation=0
seq-animation=0
indexed-float=0
seq-float=0
indexed-font-size=0
seq-font-size=0
indexed-unsupportedProperty=0
seq-unsupportedProperty=0
indexed-opacity=1
seq-opacity=1
indexed-cssFloat=1
seq-cssFloat=1
seq-order=composite,easing,offset,left,marginLeft
indexed-order=composite,easing,offset,left,marginLeft
exception=yes
```

Regression validation on the same implementation also preserves the previously
fixed keyframe parsing behavior:

```text
setKeyframes.html: Found 80 tests / 80 Pass
constructor.html: Found 175 tests / 170 Pass / 5 known Fail
```

## Remaining scope

The base-member/animation-property access order is implemented, but the exact
WebIDL dictionary timing corner where a base-member getter mutates the object
before animation-property enumeration is not separately modelled. Lone-surrogate
edge cases in JavaScript string ordering also remain outside this validated
scope. Invalid-easing validation ordering in keyframe sequences remains a
separate open defect measured by `processing-a-keyframes-argument-002.html`.
