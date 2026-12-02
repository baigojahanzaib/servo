# Increment 162: accessibility table metadata

## Finding

Servo omitted explicit ARIA table indexing metadata, so sparse or virtualized tables could not expose row/column positions, spans, or total counts.

## Change

Elements now serialize positive `aria-rowindex`, `aria-colindex`, `aria-rowspan`, `aria-colspan`, `aria-rowcount`, and `aria-colcount` values into AccessKit. Indexes are converted from ARIA's one-based values to AccessKit's zero-based representation. Invalid, zero, empty, or absent values clear the corresponding property.

## Verification

`test_accessibility_table_metadata` covers all six properties and dynamic row-index mutation.

## Remaining gaps

Table/grid roles and native table-cell structure are not yet mapped, so this metadata is groundwork rather than a complete table accessibility implementation. Role-specific validity and implicit native indexes remain unimplemented.
