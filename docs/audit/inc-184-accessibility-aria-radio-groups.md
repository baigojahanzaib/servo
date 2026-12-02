# inc-184: ARIA radio groups

## Increment

ARIA `role=radio` nodes now expose AccessKit `radio_group` membership from their nearest ancestor
`role=radiogroup`. Radios outside a radiogroup are singleton groups. Native input radio grouping by
name/form/tree-root remains distinct and takes precedence.

## Verification

Release tests on macOS arm64: `test_accessibility_aria_radio_groups` PASS and
`test_accessibility_native_radio_groups` PASS.

Remaining gap: `aria-owns` can override containment but remains unimplemented because ownership affects
tree structure.
