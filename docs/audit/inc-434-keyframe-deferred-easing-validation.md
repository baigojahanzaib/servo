# Increment 434: deferred keyframe easing validation

## Finding

Web Animations requires invalid keyframe-specific easing values to be rejected only after the complete
keyframes argument has been processed. This ordering is observable: custom iterators must be fully
iterated and animation-property getters must run before the invalid-easing `TypeError` is reported.

Servo previously canonicalized each sequenced keyframe's easing inside `process_a_keyframe_like_object`.
That correctly happened after that keyframe's own animation properties were read, but it aborted the
outer keyframes iteration immediately. As a result, later keyframes and their observable getters were
never processed. The exact WPT failures were:

- `Invalid easing values are correctly rejected after doing all the iterating`
- `Errors from invalid easings on a keyframe sequence are thrown after reading all properties`

## Implementation

Sequenced keyframes now retain their raw easing while each keyframe-like object is processed. After
the complete keyframes argument has been iterated and keyframe offsets validated, all collected
easings are canonicalized in keyframe order and the first invalid value throws. Property-indexed
keyframes already read all properties before validating their easing lists; the shared final pass also
keeps the stored easing canonical for both forms.

## Validation

Exact Linux release validation using the real WPT pages:

- `processing-a-keyframes-argument-002.html`: 7/7 pass; the two iteration-ordering failures are fixed.
- `processing-a-keyframes-argument-001.html`: 73/73 pass.
- `setKeyframes.html`: 80/80 pass.
- `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

The now-passing `processing-a-keyframes-argument-002.html` failure expectation is removed.
