# inc-372: accessibility native table cell indexes

Native `td`/`th` cells now infer zero-based AccessKit `row_index` and
`column_index` values from their position in the containing table. Explicit
`aria-rowindex`/`aria-colindex` values continue to win.

The inference intentionally handles the conservative non-spanning table case.
If any cell in the table uses `rowspan` or `colspan` greater than one, native
indexes are omitted rather than exposing incorrect grid coordinates. Full
table-grid span placement remains a follow-up.

Exact validation:

```text
test_accessibility_native_table_cell_indexes ... ok
test_accessibility_native_cell_spans ... ok
test_accessibility_table_metadata ... ok
```
