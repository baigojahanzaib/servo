# Increment 169: set size propagation

## Finding

`aria-posinset` exposed item positions, but `aria-setsize` could not be serialized directly with the same shape: ARIA writes the size on each item while AccessKit stores `size_of_set` on the containing set.

## Change

Positive `aria-setsize` values are captured on items and propagated after each accessibility-tree update to the nearest ancestor that can represent a set container, for the item role: feeds, lists, list boxes, menus, radio groups, tables/grids/tree grids, tab lists, trees, or groups. When no live descendant declares a positive set size, the container property clears.

## Verification

`test_accessibility_setsize_propagates_to_container` verifies listbox container propagation and clearing after the item attributes are removed.

## Remaining gaps

Conflicting sibling `aria-setsize` values are invalid input; the first declaration in tree order currently wins. Grouped-set semantics, hierarchical tree/table ownership, native list item inference, ownership validation, and implicit positions remain unimplemented; row-group wrappers are intentionally skipped so rows propagate to their logical table/grid container.
