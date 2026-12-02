# inc-187: ownership-aware ARIA radio groups

## Increment

ARIA radio grouping now honors `aria-owns` when a `role=radiogroup` owns non-descendant
`role=radio` nodes. Ownership takes precedence over ordinary containment for custom radios; native
`<input type=radio>` grouping by name/form/tree-root remains separate and unchanged.

## Verification

Release accessibility tests on macOS arm64:

- `test_accessibility_aria_radio_groups`: PASS — containment groups, singleton behavior, and owned
  non-descendant radios.
- `test_accessibility_native_radio_groups`: PASS.
- `test_accessibility_idref_relationships`: PASS.

## Remaining gaps

Ownership still does not restructure the accessibility tree itself; cycle-safe containment reparenting
remains a separate architectural increment.
