# inc-244 — insertText whitespace canonicalization

## Defects

The remaining measured whitespace cluster had three distinct mechanism bugs:

1. The backward scan in `canonicalize_whitespace` performed only one step. It
   did not continue after crossing toward a parent or after consuming a
   whitespace code unit, so sequences before the caret were not fully included.
2. The trailing collapsed-space removal step checked for a space at
   `text.len()` rather than at `end_offset - 1`, and did not first require
   `end_offset == end_node.len()`. It therefore never removed the redundant
   trailing space that the specification says to remove before replacement.
3. Multi-space replacement produced a non-alternating space sequence such as
   `foo &nbsp;&nbsp; bar`. The WPT expectations explicitly allow either
   alternating orientation, but not that adjacent-NBSP interior form.

Measured examples before the fix included:

```text
<div>  []abc</div>                  expected <div>&nbsp;abc</div>, got <div> &nbsp; abc</div>
<div>abc[] </div>                   expected <div>abc&nbsp;</div>, got <div>abc &nbsp;</div>
<div style=white-space:pre-line>foo[]bar</div>
                                    output was not either allowed alternating form
<div style=white-space:nowrap>foo[]</div>
                                    output was not either allowed alternating form
```

## Mechanism changes

* The backward whitespace scan now continues after ascending toward the parent
  and after consuming a whitespace code unit, matching the reference algorithm's
  repeat-until-no-progress structure.
* Trailing collapsed-space deletion now checks the final code unit at
  `end_offset - 1` only when `end_offset` is the text length.
* Canonical replacement whitespace is emitted as an alternating regular/NBSP
  sequence, with forced non-breaking line-start/line-end endpoints. The WPT
  insertText data explicitly accepts either alternating orientation. This is an
  intentional interoperability choice: the specification's pair-plus-tail
  construction can create adjacent NBSPs in the interior for lengths greater
  than three, a form that the insertText expectations do not accept.

## Validation

Compile and exact-commit release validation passed:

```text
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check
Finished dev profile successfully in 12.83s.
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo build --release
Finished release profile successfully in 8m17s.
```

Manual release-browser matrix:

```text
leading2 => <div>&nbsp;abc</div>
trail1-before => <div>abc&nbsp;</div>
trail1-after => <div>abc&nbsp;</div>
trail2-before => <div>abc&nbsp;</div>
trail1-between => <div>abc&nbsp;</div>
trail2-after => <div>abc&nbsp;</div>
preline-mid => <div style="white-space:pre-line">foo &nbsp; &nbsp;bar</div>
preline-end => <div style="white-space:pre-line">foo &nbsp; &nbsp;</div>
nowrap-mid => <div style="white-space:nowrap">foo &nbsp; &nbsp;bar</div>
nowrap-end => <div style="white-space:nowrap">foo &nbsp; &nbsp;</div>
```

The real WPT harness logic was run through a temporary instrumented copy of
`editing/run/inserttext.html` with per-result logging. Results:

```text
?2300-2900: 601 results, no panic, 597 PASS / 4 FAIL
            inc243 baseline was 587 PASS / 14 FAIL
            10 compare-innerHTML whitespace subtests fixed, 0 pass-to-fail regressions

?1-1000:    1000 results, no panic, 995 PASS / 5 FAIL
            prior captured baseline was 982 PASS / 18 FAIL
            13 compare-innerHTML whitespace subtests fixed, 0 pass-to-fail regressions

?1001-2000: 1000 results, no panic, 996 PASS / 4 FAIL
            the three-space trailing insertion foo[] + "   " passed
```

Across those exact passing results, 24 stale expected-FAIL entries were
removed: ten in `?2001-last`, one in `?1001-2000`, and thirteen in `?1-1000`.
The temporary WPT instrumentation file was not committed.

## Remaining measured failures

* `" <span> </span>[]foo"` still produces
  ` <span></span>&nbsp;foo`; the accepted forms either preserve the leading
  invisible whitespace span or remove it entirely. This is a narrower
  cross-inline-boundary invisible-whitespace deletion issue.
* `a@b<b>[]c</b>` remains an autolink/canonicalization-adjacent failure.
* Newline insertion/default paragraph separator failures remain separate.
* Image-containing nested inline selections remain the next measured insertText
  cluster and were not conflated with whitespace canonicalization.
