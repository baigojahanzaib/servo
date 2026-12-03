# inc-288: backward deletion across non-editable list islands

## Evidence

The post-inc-286 matrix left two related backward-delete merge-shape failures:

```text
<ul><li>abc</li><li contenteditable="false">def</li><li>[]ghi</li></ul>
got  <ul><li>abc<br>ghi</li></ul>
want <ul><li>abcghi</li></ul> or <ul><li>abcghi<br></li></ul>

<p>abc</p><ul><li contenteditable="false">def</li><li>[]ghi</li></ul>
got  <p>abc</p><p>ghi</p>
want <p>abcghi</p> or <p>abcghi<br></p>
```

Nearby simpler cases already passed:

```text
<p>abc</p><ul contenteditable="false"><li>def</li></ul><p>[]ghi</p>
<p>abc</p><ul><li contenteditable="false">def</li></ul><p>[]ghi</p>
```

## Diagnosis

inc-286 removed a non-editable island and then re-executed the backward-delete command. That re-execution lost the provenance that the island deletion and block-boundary deletion are one editing operation.

For the nested-list case, the second invocation saw an ordinary boundary between adjacent list items. The ordinary path inserts temporary `<br>` nodes to preserve visual line separation; deletion merging removes only one, producing `abc<br>ghi`. In these island cases the intervening non-editable block has already been consumed, so the expected merge joins the editable text directly (with only an optional trailing `<br>`).

For the paragraph-plus-list case, removing the island made the caret list item the first item. The second invocation therefore applied the ordinary first-list-item outdent path and produced a separate `<p>ghi</p>` instead of merging the item content into the preceding paragraph.

## Mechanism

Backward deletion now continues the same scan after removing a trailing non-editable island instead of recursively re-executing the command. If the direct child at the scan boundary was removed, the scan offset is decremented because following siblings shifted one index downward. Repeating the scan then examines the correct preceding sibling; if the island was nested inside a list wrapper, the wrapper is re-examined and either remains a valid merge target or has been removed as empty cleanup.

The scan records that a non-editable island was consumed. Step-14 temporary list-item `<br>` insertion is suppressed only for that same deletion operation. Ordinary adjacent-list-item deletion still uses the temporary-break behavior required by the existing list tests.

## Endpoint index correction

The first matrix exposed one regression:

```text
foo<div contenteditable="false">bar</div>[]baz
expected foobaz, got foo
```

When step 4 has already normalized the caret to `(editing host, child index)`, the original `(node, offset)` endpoint is in the same child list whose indices shift after removing the island. Scan continuation corrected `start_offset` but not that endpoint, so the final selection extended past `baz` and deleted it. The implementation now adjusts `offset` as well when `node` and `start_node` are the same container and the endpoint was after the removed child. Nested-list caret nodes are outside that shifted child list and are intentionally unchanged.

## Final validation

Exact release-build WPT matrix compared with the post-inc-287 baseline:

| Suite | Baseline | inc-288 | Fixed assertions | Regressions |
| --- | ---: | ---: | ---: | ---: |
| delete | 7804/7842 | 7806/7842 | 2 | 0 |
| forwarddelete | 7457/7491 | 7457/7491 | 0 | 0 |
| insertText | 3008/3009 | 3008/3009 | 0 | 0 |

Fixed assertions:

```text
<p>abc</p><ul><li contenteditable="false">def</li><li>[]ghi</li></ul>
<ul><li>abc</li><li contenteditable="false">def</li><li>[]ghi</li></ul>
```

The two corresponding stale WPT metadata expectations were removed. Manual probes additionally confirmed:

```text
nested middle list island      -> <ul><li>abcghi</li></ul>
paragraph plus nested list     -> <p>abcghi</p>
whole non-editable list        -> <p>abcghi</p>
list wrapper emptied by island -> <p>abcghi</p>
ordinary adjacent list items   -> unchanged foo<br>bar shape
host-level block island        -> foobaz
```
