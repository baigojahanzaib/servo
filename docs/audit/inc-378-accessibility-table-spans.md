# inc-378: Native table indexes/counts with spans

## Result

Native table accessibility geometry now uses a simple row-wise table grid instead
of withholding all inferred indexes and counts whenever `rowspan` or `colspan`
is present. Cells advance past columns occupied by row-spanning cells from
earlier rows; `rowspan` can extend the inferred row count (`rowspan="0"` spans all remaining
rows) and `colspan` advances the inferred column count. Explicit ARIA indexes/counts still win.

This is not the complete malformed-table placement algorithm, but it handles
ordinary span-using grids rather than exposing no geometry at all.

## Validation

The accessibility test fixture uses:

```html
<tr><td rowspan="2">row span</td><th colspan="3">column span</th></tr>
<tr><td>after span</td></tr>
```

Expected geometry:

- row-spanning cell: row 0, column 0
- column-spanning header: row 0, column 1
- following-row cell: row 1, column 1 (column 0 is occupied by the rowspan)
- table: 2 rows, 4 columns

Exact compilation and focused test results are recorded in the pull request.
