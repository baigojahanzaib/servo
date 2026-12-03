# inc-275: deletion whitespace across inline boundaries

## Status

Experimental implementation in progress on `devin/inc-275-delete-inline-whitespace`.

## Measured defect

Deleting whitespace beside an inline boundary incorrectly decodes non-breaking whitespace outside the boundary into an ordinary space. Examples:

```text
forwarddelete: <b>foo[] </b>&nbsp;bar
  expected <b>foo</b>&nbsp;bar
  actual   <b>foo</b> bar

delete: <b>foo </b>&nbsp;[]bar
  expected <b>foo&nbsp;</b>bar
  actual   <b>foo </b>bar
```

The same pattern occurs with one or two adjacent non-breaking spaces.

## Hypothesis and diagnosis

inc-706 added inline-boundary-aware canonical whitespace replacement for inserted text. Deletion still uses boundary-unaware canonicalization before and after removing text, so a sequence split by an inline element is canonicalized as though the boundary did not exist. The experimental fix uses inline-boundary-preserving canonicalization throughout delete, forwarddelete, and delete-the-selection.

## Validation

The first experiment still produced ordinary spaces. The missing detail was directionality: when the scan crosses an inline element before any whitespace has been counted, that boundary is before the whitespace run; only a boundary crossed after counted whitespace is after the run. After recording that distinction, manual probes pass:

```text
forwarddelete <b>foo[] </b>&nbsp;bar     => <b>foo</b>&nbsp;bar
forwarddelete <b>foo[]&nbsp;</b>&nbsp;bar => <b>foo</b>&nbsp;bar
```

Full exact-release generated WPT comparison:

```text
delete:
  before: 7842 assertions, 7739 passing / 103 failing
  after:  7842 assertions, 7742 passing / 100 failing
  fixed: 3, new failures: 0

forwarddelete:
  before: 7491 assertions, 7398 passing / 93 failing
  after:  7491 assertions, 7400 passing / 91 failing
  fixed: 2, new failures: 0
```

Full insertText was also run because replacement insertion shares delete-the-selection. It has six multi-character replacement failures in inputs containing no whitespace at all. Since canonical whitespace cannot mutate those inputs and those cases were passing before the already-merged inc-274 placeholder change, they are attributed to inc-274 rather than this patch and are a separate follow-up defect. Five stale delete/forwarddelete expectations were removed.
