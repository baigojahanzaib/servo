# inc-329: newline-containing collapsed whitespace deletion

## Measured defect

Generated delete/forwarddelete cases in `pre-line` and `nowrap` did not delete newline-containing whitespace as one logical unit. For example:

```text
<div style=white-space:nowrap>foo \n[]bar</div>
```

Backspace deleted only the newline, leaving the preceding collapsed space behind as `foo bar`; WPT expects `foobar`. Mirrored forward-delete cases had the same one-byte-at-a-time defect.

## Trace-derived diagnosis

The plain-space control already worked:

```text
foo  []bar
```

Exact traces showed canonicalization reducing `foo  bar` to `foo bar` before the deletion command removed the remaining logical whitespace. Newline-containing sequences produced no canonicalization at all because both whitespace scans in `canonicalize_whitespace_impl` recognized only ASCII space and NBSP.

A second `pre-line` branch was positional rather than modal: spaces immediately after a preserved newline are invisible line-start whitespace, but `collapse_spaces` only recognized line starts at element boundary offset zero, not intra-text positions after `\n`.

## Fix

Canonical whitespace scanning is now white-space-mode-aware:

* LF/CR participate in canonical whitespace scanning only in `white-space-collapse: collapse` (`normal`/`nowrap`), where they are collapsible whitespace.
* They remain excluded in `pre-line`, where they are preserved hard breaks.
* Redundant collapsible whitespace characters are removed as one logical whitespace unit rather than only redundant ASCII spaces.
* A canonicalization position immediately after a preserved newline starts in collapsed-whitespace mode, so line-start spaces in `pre-line` are removed before the newline itself is deleted.
* Forward deletion of a preserved newline also consumes following collapsible line-start whitespace.
* A solitary source newline is preserved as a newline during canonical replacement. This prevents canonicalization from serializing trailing source newlines as NBSP in cases such as `<div style=white-space:nowrap>foo\nb[]</div>`.
* Tabs remain outside the scan set: including them regressed literal-tab `insertText` behavior.

## Validation

Exact release traces showed the expected transformations:

```text
delete nowrap:   "foo \nbar" offset 5 -> canonical "foo bar" offset 4 -> delete remaining space
delete pre-line: "foo\n bar" offset 5 -> canonical "foo\nbar" offset 4 -> delete newline
forward nowrap:  "foo \nbar" offset 3 -> canonical "foo bar" offset 3 -> delete remaining space
forward pre-line: end_offset 4 extended to 5, deleting newline plus following line-start space
```

Targeted WPT validation passed all eight newline-containing cluster assertions and kept these controls passing:

* `foo  []bar` delete
* `foo[]  bar` forwarddelete
* `<div style=white-space:nowrap>foo\nb[]</div>` delete
* literal-tab `insertText` in text and autolink contexts

Exact-commit full generated matrices compared with the post-inc-323 baseline, with the already merged inc-325/inc-326 forwarddelete improvements accounted for in the fixed rows:

| Suite | Baseline compare failures | Final inc-329 compare failures | Regressions |
| --- | ---: | ---: | ---: |
| delete | 14 | 10 | 0 |
| forwarddelete | 17 | 9 | 0 |
| insertText | 0 | 0 | 0 |

The four forwarddelete improvements outside this whitespace cluster are the previously merged table-cell and placeholder-block fixes present in the current baseline branch but absent from the older comparison log.

The remaining newline-related measured defects are the terminal preserved-newline placeholder cases (`pre`/`pre-wrap`/`pre-line` backward delete after final content) and the `<div style=white-space:nowrap>[]f\nbar</div>` forwarddelete case. They are deliberately outside this increment.

The exact release build completed successfully. Final full-matrix logs are `/home/ubuntu/wltest/inc329final-{delete,forwarddelete,inserttext}-*.log`; the comparison transcript is `/tmp/inc329final-compare.txt`.
