# inc-360: table rows must not be named from contents

## Status

Fixed and validated on Linux AT-SPI.

## Defect

Servo treated the ARIA `row` role as a name-from-content role. A table row containing
`Head` and `Data` therefore exposed the concatenated accessible name `HeadData`,
while browser platform trees expose no row name unless author naming semantics apply.

## Fix

`Role::Row` is no longer included in the name-from-content role set. Cell, row
header, and column header roles still use descendant text as before.

## Exact validation

Release Linux AT-SPI output for `<table><tr><th>Head</th><td>Data</td></tr></table>`:

```text
table row '' children=2
row header 'Head' children=1
table cell 'Data' children=1
```

Exact accessibility-test compilation and the release shell build pass.
