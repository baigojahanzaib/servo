# Increment 163: `aria-controls` relationships

## Finding

Servo did not expose ARIA IDREF relationships because AccessKit relationships require tree-local `NodeId` values while per-node serialization only has DOM access.

## Change

Elements now retain their DOM id and unresolved `aria-controls` targets during normal property updates. After each accessibility tree update, the tree builds a DOM-id-to-NodeId map and resolves controls relationships tree-wide. This lets relationships appear or disappear correctly when either the source attribute or the target node changes.

## Verification

`test_accessibility_aria_controls_relationship` starts with a missing target, dynamically inserts the referenced panel, and verifies that the serialized button controls the new panel node.

## Remaining gaps

`aria-details`, `aria-flowto`, `aria-owns`, `aria-errormessage`, `aria-activedescendant`, and relationship-backed `aria-labelledby`/`aria-describedby` node references still need the same treatment. `aria-owns` may also require tree-structure semantics beyond a simple relationship property. Duplicate HTML ids resolve nondeterministically, matching their invalid-authoring status.
