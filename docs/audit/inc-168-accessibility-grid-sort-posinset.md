# Increment 168: grid roles, sorting, and set positions

## Finding

Table structure now exposed basic roles, header roles, indexes, spans, and counts, but interactive grid role tokens were still filtered out. Header sort state and per-item set positions were not serialized.

## Change

ARIA `grid`, `gridcell`, and `treegrid` roles are safe-listed. Row and column headers serialize recognized ascending, descending, and other `aria-sort` values; `none` and invalid values remain absent. Items serialize one-based `aria-posinset` as AccessKit's zero-based `position_in_set`.

## Verification

`test_accessibility_grid_roles_sort_and_posinset` covers grid/gridcell exposure, zero-based position conversion, and dynamic sort mutation.

## Remaining gaps

`aria-setsize` requires tree-wide propagation onto the containing set because AccessKit stores size on the container while ARIA writes it on each item. Native table implicit indexes, ownership validation, and grid keyboard interaction remain unimplemented.
