# inc-264: inline-boundary whitespace canonicalization

## Status

Implemented and validated on `devin/inc-264-inline-boundary-space`.

## Defect

The remaining measured `insertText` compare-innerHTML failure was:

```text
[["inserttext"," "]] "a@b<b>[]c</b>"
```

Servo and Chromium emit `a@b<b> c</b>`, while WPT requires `a@b<b>&nbsp;c</b>`. This is a spec-suite conformance issue rather than Chromium parity.

## Mechanism

Whitespace canonicalization treats hard line boundaries as non-breaking, but did not account for inline element boundaries crossed while scanning the canonical whitespace sequence. A single space inserted at the start of an inline element can therefore remain collapsible even though the canonical sequence crosses an element boundary. The implementation now tracks whether the backward scan crosses out of an inline element before the whitespace sequence, and whether the forward scan crosses out of an inline element after it. Those boundary contacts make the corresponding end of the canonical replacement sequence non-breaking.

The boundary-preserving mode is scoped to the post-insertion canonicalization in `insertText`. An initial unscoped experiment also changed delete/forwarddelete canonicalization and caused a real regression in `foo []<span>&nbsp;</span> bar` backward deletion (`foo<span> </span>&nbsp;bar` instead of an accepted shape). That global interpretation is therefore refuted; deletion behavior remains on the standard canonicalization path.

Only element nodes count as inline boundaries. Text nodes are also "inline nodes" in the editing specification's broad sense, but a split text node is not an element boundary and must not trigger this rule.

## Validation

Interim release validation of the mechanism before insertion-only scoping:
- Real WPT `insertText`: `?1-1000` 1000/1000, `?1001-2000` 999/1000 with only the pre-existing styleWithCSS state failure, and `?2001-last` 1009/1009. The target inline-boundary compare assertion passed.
- Full delete/forwarddelete sweep of that experiment had zero unexpected failures except the deletion regression above, which motivated the final insertion-only scope.
- Final exact-commit release validation: `?1-1000` 1000/1000, `?1001-2000` 999/1000 with only the pre-existing styleWithCSS state failure, and `?2001-last` 1009/1009. Zero regressions or panics. The target inline-boundary compare assertion passed and its metadata entry was removed.
