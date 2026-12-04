# inc-326: table-cell boundaries restore invisible breaks

## Measured defect

Generated forwarddelete cases:

```text
<table><tr><td>foo[]<br><td>bar</table>
<table><tr><td>foo[]<br><tr><td>bar</table>
```

The trailing `<br>` in the first cell is invisible editing whitespace. Since forward deletion cannot delete or merge visible content across the table-cell boundary, the WPT expectation preserves that `<br>`. Servo removed it while otherwise leaving the table unchanged.

## Diagnosis

The forward-deletion scan removes the invisible trailing `<br>` while looking for a visible deletion target. It then crosses into the next table cell, so the final deletion range is not collapsed. Table cells are excluded from ordinary delete-the-selection node removal and do not merge like ordinary paragraphs, so no visible content is actually deleted. Because the range is non-collapsed, the existing invisible-node restoration path does not run and the originally invisible `<br>` is lost.

## Fix

Before deleting the final range, forward deletion now compares the nearest table-cell inclusive ancestor of the original scan position and of the scan endpoint. If both positions are in cells and the cells differ, the scan is treated as a no-op: removed invisible nodes are restored and the command returns without deleting the range.

This does not prevent deletion of a table as an atomic element when the endpoint is outside a cell; it only blocks the false content-merge shape where both endpoints are inside different cells.

## Validation

Exact-commit release build.

Targeted generated WPT range `forwarddelete.html?1395-1415`: both table-cell assertions pass, 21/21 assertions passing in the range.

Full generated matrices compared with the post-inc-323 baseline:

| Suite | Baseline compare failures | inc-326 compare failures | Fixed | Regressions |
| --- | ---: | ---: | ---: | ---: |
| delete | 14 | 14 | 0 | 0 |
| forwarddelete | 17 | 15 | 2 | 0 |
| insertText | 0 | 0 | 0 | 0 |

The branch did not include the simultaneously opened inc-325 change, so the two inc-325 placeholder-block failures remained in this run and are not counted as regressions. The two fixed table metadata expectations were removed.
