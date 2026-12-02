# Increment 166: table header roles

## Finding

Native `th` elements had no header role. HTML-AAM expects header cells to distinguish row headers from column headers, while ARIA header roles were absent from Servo's restrictive role safe-list.

## Change

`th` now maps to `ColumnHeader` or `RowHeader`. Explicit `scope` values win. Without `scope`, headers in `thead` and headers in all-header rows are column headers; a leading header in a mixed row is a row header. ARIA `rowheader` and `columnheader` tokens are also exposed.

## Verification

`test_accessibility_table_header_roles` covers implicit `thead` column headers, leading row headers in mixed body rows, and explicit `scope="col"` override.

## Remaining gaps

The automatic heuristic does not implement the full HTML table header inference algorithm, especially irregular tables, spans, nested tables, and ambiguous `tfoot` structure. Grid-specific roles and header association metadata remain unimplemented.
