# inc-325: forward-delete through trailing placeholder blocks

## Measured defect

The final generated forwarddelete whitespace/block cases were:

```text
<p>abc{}<br> </p><p><br></p>
<p>abc{}<br> </p> <p><br></p>
```

Both should become only `<p>abc</p>`. Servo deleted the invisible break/trailing whitespace in the first paragraph but left the following placeholder-only paragraph behind.

## Diagnosis

Instrumentation showed that execution never reached the visible-`<br>` fast path. The initial forward scan removes the `<br>` as invisible block-edge content and lands in the remaining one-character whitespace text node. Step 5 then deletes that final visible whitespace character as an ordinary text deletion and returns before block-boundary scanning can consider the next paragraph.

Thus the operation has already consumed invisible block-edge content and the final visible whitespace in the block, but it does not consume the placeholder-only empty block adjoining that same logical editing position.

A first attempt to include every placeholder-only block during the later scan had no effect because this path returns in step 5 first. A second attempt keyed to visible terminal-`<br>` deletion likewise had no effect because this case is not the visible-`<br>` path.

## Fix

When step 5 deletes through the end of a text node after the scan has removed invisible nodes, forward deletion now also removes:

- following invisible sibling whitespace; and
- a following placeholder-only empty block chain (`<p><br></p>` and now-empty editable ancestors).

This keeps ordinary text deletion unchanged: the cleanup only applies after invisible block-edge content has already been consumed and the text deletion reaches the end of its text node.

## Validation

Exact-commit release build.

Targeted generated WPT range `forwarddelete.html?7480-7491`:

- `<p>abc{}<br> </p><p><br></p>` passes;
- `<p>abc{}<br> </p> <p><br></p>` passes;
- the trailing `white-space:pre` control still passes;
- no diagnostic output remains.

Full generated matrices compared with the post-inc-323 baseline:

| Suite | Baseline compare failures | inc-325 compare failures | Fixed | Regressions |
| --- | ---: | ---: | ---: | ---: |
| delete | 14 | 14 | 0 | 0 |
| forwarddelete | 17 | 15 | 2 | 0 |
| insertText | 0 | 0 | 0 | 0 |

The two fixed stale forwarddelete metadata expectations were removed.
