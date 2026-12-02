# Increment 165: basic table roles

## Finding

Servo exposed table content as generic containers, so assistive technology could not recognize table, row-group, row, or cell structure even though explicit table metadata serialization now exists.

## Change

Native `table`, implicit or explicit row groups (`thead`/`tbody`/`tfoot`), `tr`, and `td` now map to AccessKit table roles. The ARIA `table`, `row`, and `cell` role tokens are also safe-listed because their indexing/count properties are now serialized.

## Verification

`test_accessibility_basic_table_structure` covers a native table with a parser-inserted row group, row, cell, and text content.

## Remaining gaps

Header cells are not yet mapped because correct row-vs-column header inference requires table structure and `scope` analysis. Grid roles, selection, sorting, required-child validation, and implicit row/column indexes remain unimplemented.
