# inc-375: accessibility native table counts

Native tables now infer AccessKit `row_count` and `column_count` from their
rows and direct `td`/`th` cells. Explicit `aria-rowcount`/`aria-colcount`
values continue to win. Span-using tables conservatively omit inferred counts
rather than exposing incorrect dimensions; full table-grid span placement
remains follow-up work.

Exact validation (single-threaded because these integration tests use global
Servo options):

```text
test_accessibility_native_table_counts ... ok
test_accessibility_native_cell_spans ... ok
```
