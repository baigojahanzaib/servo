# inc-270: collapsed delete across list-item boundaries

## Status

Implementation in progress on `devin/inc-270-list-item-delete`, temporarily based on the inc-269 branch until that enablement fix merges.

## Measured defect

WPT expects backward delete at the start of a non-first list item to merge the items while preserving their visual line separation:

```text
<ol><li>foo<li>[]bar</ol>
=> <ol><li>foo<br>bar</li></ol>
```

Servo joins the items without the required `<br>`. Paragraph-containing variants must preserve their block structure rather than flattening or inserting a break.

## Diagnosis

The delete command has the relevant spec steps 14 and 15 marked TODO. Step 14 appends one or two temporary breaks to the previous item so inline content remains on separate visual lines after deletion. Step 15 clones the original range, deletes exactly the boundary between adjacent list items, then restores the original range. Deleting only the boundary prevents block children from being flattened incorrectly.

## Fix under test

Implement both missing steps for `li`, `dt`, and `dd`, using the editing spec's one-or-two-break rule and cloned-range restoration.
