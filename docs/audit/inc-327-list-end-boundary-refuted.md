# inc-327: list end-boundary merge suppression refuted

## Measured defect

Generated delete/forwarddelete case:

```text
<ol><li>foo</ol>[bar<ol><li>]baz</ol>
```

The selection deletes only the bare text `bar`; it does not delete any content inside the following list item. WPT expects both lists to survive:

```text
<ol><li>foo</li></ol><ol><li>baz</li></ol>
```

Servo instead produced a trailing bare `baz`.

## Tested hypothesis

A temporary implementation treated an end boundary at the start of a list item's content as not participating in block merging during ordinary noncollapsed selection deletion. Collapsed delete/forwarddelete scans were explicitly opted back into the old behavior through a separate internal entry point, since those scans intentionally synthesize noncollapsed ranges in order to merge blocks.

The narrow targeted cases passed in both directions.

## Refutation

Full generated matrices showed that this shape is not a safe general rule. Even after restricting suppression to `HTMLLIElement` end blocks, compare-innerHTML results regressed 25 assertions in delete and 25 in forwarddelete. Representative regressions included:

```text
<p>foo<ol><li>ba[r<li>b]az</ol><p>quz
<ol><li>fo[o</ol><ol><li>b]ar</ol>
foo[<ol><li>]bar</ol>
<ul><li>[abc</li><li>def]</li></ul>
```

These cases require list-item/block merging even when equivalent-point normalization can place an end boundary at or near a list-item boundary. The simple “end at start of list-item content means no merge” hypothesis therefore conflates genuinely untouched end blocks with selections that intentionally cross list structure.

The production change was reverted. No metadata expectations were changed.

## Consequence

The direct list case remains a measured defect. A correct fix needs to distinguish selections whose end side contributes no contained content from selections crossing or partially including list structure; endpoint offset alone is insufficient.
