# Increment 224 — native table cell spans

Native `rowspan` and `colspan` on `<td>` and `<th>` now serialize as accessibility `RowSpan` and
`ColumnSpan` metadata when explicit ARIA span attributes are absent. This exposes ordinary authored
table structure without requiring redundant ARIA annotations.
