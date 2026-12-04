# inc-334: whitespace at the start of inline elements

## Measured defects

```text
foo []<span>&nbsp;</span> bar      (backward delete)
foo[] <span>&nbsp;</span> bar      (forward delete)
```

Deleting the ordinary space before the span exposes the span's NBSP at the start of the remaining whitespace run. WPT accepts the span whitespace remaining NBSP with either an ordinary or non-breaking following space. Servo instead rewrote the span content to an ordinary space and the following space to NBSP.

## Mechanism hypothesis

After deletion, canonicalization scans forward from the boundary before the span. It enters the inline `span` before consuming any whitespace, so that inline boundary is before the whitespace run and must force the first replacement whitespace character to be non-breaking. The implementation only recorded inline boundaries while ascending out of inline nodes; it did not record the initial descent into an inline element. Consequently the canonical sequence started with an ordinary space.

## Fix

When forward whitespace scanning enters an inline element before any whitespace has been consumed, treat that as an inline boundary before the whitespace. Also treat a boundary after an inline element as an end boundary only when the whitespace run does not continue outside that element; otherwise it is interior to the run and must not force the final whitespace character to be non-breaking.

## Validation

Exact release validation at the final commit:

- delete: 7836→7837 passing assertions; exactly the backward target fixed; zero regressions
- forwarddelete: 7483→7484 passing assertions; exactly the forward target fixed; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions

No stale WPT metadata entries existed for these two rows.
