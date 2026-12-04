# inc-330: terminal preserved-newline deletion placeholder

## Measured defect

Backward deletion after the final visible character in a preserved-newline block leaves a single terminal newline:

```text
<div style=white-space:pre>foo\nb[]</div>
<div style=white-space:pre-wrap>foo\nb[]</div>
<div style=white-space:pre-line>foo\nb[]</div>
```

Deleting `b` produced `foo\n`. A newline at the very end of a block does not itself create a visible final empty line, so the editable line is lost. WPT accepts either a second newline or an explicit `<br>` after the newline.

## Mechanism

The deletion scan and same-text deletion are otherwise correct. The missing piece is block-end line preservation after the visible character is removed. Once the remaining text ends in exactly one preserved newline and is the final direct content of its block parent, deletion must materialize the empty final line.

## Fix

After the simple backward text deletion path, detect that terminal state in `Preserve`/`PreserveBreaks` white-space modes and append an explicit `<br>` to the block. The helper requires exactly one trailing newline so already-visible blank lines represented by two terminal newlines are not given an extra break.

## Validation

Exact-commit full generated matrices compared with the post-inc-329 baseline:

| Suite | Baseline compare failures | inc-330 compare failures | Regressions |
| --- | ---: | ---: | ---: |
| delete | 10 | 7 | 0 |
| forwarddelete | 9 | 9 | 0 |
| insertText | 0 | 0 | 0 |

The three fixed rows are exactly the `pre`, `pre-wrap`, and `pre-line` terminal-newline cases. Full logs are `/home/ubuntu/wltest/inc330full-{delete,forwarddelete,inserttext}-*.log`; the comparison transcript is `/tmp/inc330compare.txt`.
