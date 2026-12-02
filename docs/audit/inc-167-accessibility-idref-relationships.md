# Increment 167: IDREF relationships and HTML ids

## Finding

The `aria-controls` mechanism proved that relationship resolution must be tree-wide, but most ARIA IDREF relationships still were not exposed. DOM ids themselves also were not serialized even though AccessKit has an explicit `html_id` property. Resolution through an unordered hash map made duplicate-id behavior nondeterministic, and removed subtree descendants could still be treated as live sources or targets.

## Change

Elements now serialize non-empty DOM ids as AccessKit `html_id`. The post-update relationship resolver covers `aria-controls`, `aria-details`, `aria-flowto`, `aria-describedby`, `aria-labelledby`, `aria-activedescendant`, and `aria-errormessage`. Targets are collected in accessibility tree order, so the first duplicate id wins consistently, and nodes outside the live tree are neither sources nor targets.

Single-IDREF attributes are resolved only when their value is one whitespace-free token. IDREF lists preserve author-specified order for targets that exist in the accessibility tree.

## Verification

`test_accessibility_idref_relationships` dynamically inserts all target elements independently of the source, verifies list ordering and scalar references through raw AccessKit node ids, then removes the active-descendant target and verifies that the reference clears.

## Remaining gaps

`aria-owns` is not yet exposed because correct ownership can alter tree structure rather than only adding a reference. `aria-activedescendant` serialization does not yet implement focus or selection behavior by itself. Text fallback naming and referenced-node relationships can diverge when referenced content is hidden or when name computation must descend into embedded controls.
