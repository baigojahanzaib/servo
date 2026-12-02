# Increment 164: accessibility row/column index text

## Finding

Servo omitted `aria-rowindextext` and `aria-colindextext`, so tables using non-numeric or sparse indexes could not expose human-readable position labels.

## Change

Elements now serialize non-empty trimmed row and column index text into AccessKit. Empty or absent values clear the properties, and dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_index_text` covers initial serialization and dynamic row-index-text mutation.

## Remaining gaps

Table/grid roles and native table structure remain unmapped; this is complementary metadata groundwork.
