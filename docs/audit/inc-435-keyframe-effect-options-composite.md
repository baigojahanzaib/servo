# Increment 435: keyframe effect timing defaults and composites

## Finding

The remaining `KeyframeEffect` constructor failures were three independent exposure/conversion defects:

1. A newly initialized effect used `FillMode::None` internally even though the specified default is
   `auto`. Constructors with omitted or numeric options therefore reported the wrong `getTiming().fill`.
2. Effect-level easing parsing accepted a valid prefix instead of requiring the input to be consumed,
   so multi-value easing strings such as `ease-in-out, ease-out` were incorrectly accepted.
3. The effect-level `composite` and `iterationComposite` attributes were not exposed. `composite`
   also was not assigned from `KeyframeEffectOptions` or copied by the copy constructor.

## Implementation

Initial specified timing now uses the spec default `FillMode::Auto`. Effect-level easing is parsed
with `parse_entirely`, rejecting trailing input. `KeyframeEffect` exposes and stores `composite` and
`iterationComposite`, applies constructor `composite` options, copies both fields in the copy
constructor, and invalidates script animation replacements when either attribute is assigned.

## Validation

Exact Linux release validation using real WPT pages:

- `constructor.html`: 175/175 pass; the constructor expectation file is removed.
- `copy-constructor.html`: 5/5 pass.
- `setKeyframes.html`: 80/80 pass.
- `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

Remaining limitation: these fields are now exposed and propagated through script effect replacement,
but composite/iteration-composite sampling semantics remain part of the broader keyframe composition
implementation rather than newly implemented here.
