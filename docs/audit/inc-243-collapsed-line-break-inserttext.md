# inc-243 — insertText around collapsed line breaks

## Defect

The measured `editing/run/inserttext.html` cluster was:

```text
abc<br>{}                                             expected abcd, got abc<br>d
abc<br>{}<br>                                         expected abc<br>d, got abc<br>d<br>
<span contenteditable=false>abc</span><br>{}          expected <span ...>abc</span>d
<div contenteditable=false><span contenteditable>abc<br>{}</span></div>
                                                       expected abcd inside the editable span
<p>a<br>{}<span></span></p>                            expected <p>ab<span></span></p>
<div>a<br>{}<span></span><p>c</p></div>                expected insertion as bc in the following p
```

Servo's `insertText` implementation already had the specification step that
removes a collapsed line break when it is the sole child of the insertion
container. That handles `<br>{}` but not the more general caret/placeholder
cases above.

## Mechanism changes

`insertText` now treats a collapsed trailing `<br>` as the placeholder for the
caret position rather than as meaningful line-break content:

1. When the insertion point immediately follows an editable collapsed `<br>`,
   the following sibling chain is classified before inserting.
2. If only invisible inline nodes follow and then a block follows, insertion is
   relocated to the first editable text position in that following block. This
   implements the measured/commented WPT behavior for
   `<div>a<br>{}<span></span><p>c</p></div>` without deleting the separating
   `<br>`.
3. Otherwise, if no visible inline box follows before the end of the block,
   the placeholder `<br>` is removed and the insertion point moves back to the
   position it was holding. Text then joins the preceding editable text where
   the ordinary insertion algorithm already does so.
4. A collapsed `<br>` immediately after the insertion point is likewise
   removed when it is only a trailing line placeholder. This handles
   `abc<br>{}<br>`, where typing supplies content to the second line and the
   final placeholder must disappear.
5. Empty inline elements made visible by box-affecting style are not treated
   as invisible merely because they have no visible descendants. The mechanism
   checks for a non-zero laid-out border-box area, preserving the measured
   `white-space:pre-wrap`/`padding:1px` cases where text must remain after the
   `<br>` and before the visible span.

## Validation

Compile and exact-commit release validation passed:

```text
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check
Finished dev profile successfully in 12.83s.
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo build --release
Finished release profile successfully in 7m59s.
```

Manual release-browser matrix, using the exact parent/offset positions created
by the WPT `{}` markers:

```text
empty => a
plain => abcd
two-br => abc<br>d
noneditable => <span contenteditable="false">abc</span>d
nested => <div contenteditable="false"><span contenteditable="">abcd</span></div>
empty-span-corrected => <p>ab<span></span></p>
following-block => <div>a<br><span></span><p>bc</p></div>
visible-inline => <p style="white-space:pre-wrap">a<br>b<span style="padding:1px"></span></p>
visible-inline-block => <div style="white-space:pre-wrap">a<br>b<span style="padding:1px"></span><p>c</p></div>
```

The real WPT harness logic was run through a temporary instrumented copy of
`editing/run/inserttext.html` with per-result logging at range `?2300-2900`.
It produced 601 subtest results and no panic. Comparing the pre-fix and
post-fix logs at the same range:

```text
before: 581 PASS / 20 FAIL
after:  587 PASS / 14 FAIL
fixed compare-innerHTML subtests: 6
pass-to-fail regressions: 0
```

The six fixed subtests were exactly:

```text
[["inserttext","d"]] "abc<br>{}" compare innerHTML
[["inserttext","d"]] "abc<br>{}<br>" compare innerHTML
[["inserttext","d"]] "<span contenteditable=false>abc</span><br>{}" compare innerHTML
[["inserttext","d"]] "<div contenteditable=false><span contenteditable>abc<br>{}</span></div>" compare innerHTML
[["inserttext","b"]] "<p>a<br>{}<span></span></p>" compare innerHTML
[["inserttext","b"]] "<div>a<br>{}<span></span><p>c</p></div>" compare innerHTML
```

Those six exact expected-FAIL metadata entries were removed. The temporary WPT
instrumentation file was not committed.

## Remaining limitations

* The visible-inline check uses non-zero border-box area as a practical layout
  signal. It is not a complete implementation of browser line-box visibility;
  zero-width but line-height-affecting inline constructs can still be
  misclassified.
* Following-block relocation chooses the first editable non-empty text
  descendant in that block, falling back to the block start. More complex
  nested noneditable/editability boundaries and unusual block starts remain
  under-validated.
* The scan for invisible inline nodes and a following block currently works
  across siblings of the `<br>` in its insertion container; deeply nested
  inline boundary shapes can require broader tree-order reasoning.
* Whitespace canonicalization around inserted spaces, multi-space insertion
  under `pre-line`/`nowrap`, and image-containing nested inline selections
  remain separate measured insertText clusters. They were not conflated with
  this line-break mechanism.
