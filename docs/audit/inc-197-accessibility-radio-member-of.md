# Increment 197 — radio-group membership edges

ARIA radio buttons now expose AccessKit `MemberOf` for their containing or ownership-inferred
`radiogroup`. This complements the flat `radio_group` member list with the reverse group edge needed
by platform adapters, especially when `aria-owns` creates grouping that is not represented as normal
accessibility containment. Native radio inputs and ungrouped custom radios remain without `MemberOf`
because HTML native groups have no distinct group object in the accessibility tree.

Verification:

- `test_accessibility_aria_radio_groups`: PASS
- `test_accessibility_native_radio_groups` exact: PASS
- `test_accessibility_native_radio_groups_shadow_roots`: PASS
