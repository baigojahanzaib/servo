# Increment 423: counter-use instantiation

## Finding

CSS Lists specifies that `counter()` and `counters()` instantiate a missing zero-valued counter when
the counter is not otherwise present. This has two observable consequences: `counters()` serializes
one zero value rather than empty text, and the instantiated counter participates in later counter
scope during the same document-order pass.

Before this change Servo produced empty text for a missing `counters()` counter and did not model the
instantiation side effect. Counter state resolution now scans effective generated-content items after
the reset/increment/set phases and instantiates missing counters referenced by `counter()` or
`counters()`. The resolver already processes generated pseudo-elements in flattened-tree order, so the
new instance is available to descendants and later generated content according to the existing scope
model. Point-of-use fallback also returns one zero value if no snapshot entry exists, keeping missing
`counters()` output non-empty even in unusual partial-layout cases.

Chromium headless CDP evidence on this VM shows the user-visible missing-counter serialization (`0`),
but a nested-reset probe did not preserve a use-instantiated pseudo-element counter (`5` rather than
the CSS Lists result `0.5`). Servo follows the specification text here: counter functions instantiate
missing counters, and pseudo-elements participate in counter scope. This is an obscure edge case, but
it is observable through nested `counters()` output.

## Validation

Linux validation with the HarfRust-only Servo test configuration:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_generated_content_missing_counters_instantiate_zero` passes.
- `test_accessibility_generated_content_counter_use_scopes_nested_reset` passes.
- `test_accessibility_generated_content_nested_counters` passes.
- `test_accessibility_generated_content_counter_set_and_reset` passes.

## Remaining limitations

- Counter properties on `::marker` and nested pseudo-elements are not simulated.
- Alternative-text counter uses after the `/` separator are not instantiation inputs yet; primary
  generated-content items are.
- Counter scoping remains a layout-pass flattened-tree simulation rather than a direct implementation
  of the specification's parent/preceding-sibling inheritance algorithm.
