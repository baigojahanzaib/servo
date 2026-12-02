# inc-186: `aria-owns` relationship resolution

## Increment

`aria-owns` IDREF lists are now stored during accessibility serialization and resolved tree-wide into
AccessKit `owns` node relationships. As with the other IDREF relationships, targets created after the
source resolve once they appear, and relationships disappear when targets leave the accessibility tree.

## Verification

Release accessibility test on macOS arm64:

- `test_accessibility_idref_relationships`: PASS — verifies multi-target `owns` serialization and dynamic
  target removal.

## Remaining gaps

This serializes the ownership relationship but does not yet restructure the accessibility tree so owned
nodes replace their DOM-parent containment. Correct ownership restructuring can affect sibling order and
must handle cycles, so it remains a separate architectural increment. ARIA radio grouping still uses
containment rather than `aria-owns`.
