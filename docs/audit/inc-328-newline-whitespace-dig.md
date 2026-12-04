# inc-328: newline collapsed-whitespace deletion dig

## Measured cluster

The remaining generated delete/forwarddelete failures include a concentrated whitespace cluster:

```text
<div style=white-space:pre-line>foo\n []bar</div>        delete
<div style=white-space:nowrap>foo \n[]bar</div>          delete
<div style=white-space:nowrap>foo\n []bar</div>          delete
<div style=white-space:nowrap>foo\n\n[]bar</div>         delete
<div style=white-space:pre-line>foo[]\n bar</div>        forwarddelete
<div style=white-space:nowrap>foo[] \nbar</div>         forwarddelete
<div style=white-space:nowrap>foo[]\n bar</div>         forwarddelete
<div style=white-space:nowrap>foo[]\n\nbar</div>        forwarddelete
<div style=white-space:nowrap>[]f\nbar</div>            forwarddelete
```

In these cases a whitespace sequence collapses to at most one rendered whitespace. WPT expects deleting that logical whitespace unit to remove all of its source whitespace, producing `foobar`/`bar`. Servo deletes only one byte and canonicalizes the remainder back into a rendered whitespace.

## Important control

Plain collapsed spaces already behave correctly:

```text
foo  []bar
```

Both spaces are deleted together and the result is `foobar`. This means the editing engine already has the correct high-level atomic-collapsed-whitespace behavior for ordinary spaces. The defect is specifically in newline-containing/newline-adjacent canonicalization, not a missing deletion-loop concept.

## Source-level pin

Backward deletion canonicalizes whitespace at the caret before choosing a deletion target (`delete.rs` step 2). Forward deletion mirrors this. Canonicalization is implemented by `canonicalize_whitespace_preserving_inline_boundaries` in `contenteditable/node.rs`; its fix-collapsed-space loop deletes redundant whitespace before canonicalizing the remainder.

The newline-specific branch uses `Text::has_preserved_newline_at`. That helper currently recognizes only `WhiteSpaceCollapse::PreserveBreaks` (`pre-line`), while `pre`/`pre-wrap` use `WhiteSpaceCollapse::Preserve`. It also indexes the character at `offset`, while surrounding canonicalization logic often reasons about the character before or after an offset depending on direction. These two details are strong suspects but were not validated as a production fix in this increment.

A further direct read of `canonicalize_whitespace_impl` shows that its backward scan (step 3.3) and forward scan (step 7.3) only recognize ASCII space and NBSP. They do not recognize `\n` or `\t` at all, even in `nowrap`, where those characters participate in collapsed whitespace. That omission is the most concrete mechanism pin for the `nowrap` failures. `pre-line` still needs mode-specific treatment because newlines are preserved as breaks there while adjacent spaces remain collapsible.

## Why broad rewriting is dangerous

inc-324 already refuted three broad whitespace-canonicalization rewrites after full-matrix regressions. This cluster must therefore be fixed with narrowly derived before/after transformation traces for each white-space mode, not by globally treating NBSP or newline as a hard edge.

## Next implementation shape

Instrument one backward and one forward case in each of `pre-line` and `nowrap`, logging the exact text before canonicalization, after canonicalization, the selected deletion range, and the final text. Compare those traces with the passing plain-space control `foo  []bar`. Then adjust only the proven newline branch/offset logic and run full delete, forwarddelete, and insertText matrices.
