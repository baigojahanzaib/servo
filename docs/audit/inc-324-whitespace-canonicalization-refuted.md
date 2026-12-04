# inc-324: whitespace canonicalization experiments (refuted)

## Question

Can the remaining inline-boundary/NBSP deletion failures be fixed by making canonical whitespace replacement idempotent, or by treating non-breaking spaces as hard edges of collapsible whitespace runs?

Measured motivating cases:

```text
delete:       foo []<span>&nbsp;</span> bar
forwarddelete: foo[] <span>&nbsp;</span> bar
```

Both produced `foo<span> </span>&nbsp;bar` before the experiment. The forward case must preserve the ordinary space after the span; the backward case accepts either that shape or an all-NBSP shape.

## Experiment 1: skip rewriting all-NBSP runs

A patch avoided rewriting a scanned whitespace run when it contained no ordinary U+0020 spaces. This improved the motivating backward case and preserved the inc-275 boundary cases, but full matrices showed regressions:

- delete: two fixed, two regressed;
- forwarddelete: eight regressed;
- insertText: new compare failures around existing NBSP text, including `foo&nbsp;[]`.

Therefore even this narrow non-idempotence guard is not behaviorally neutral and is refuted as a fix.

## Experiment 2: treat NBSP as a hard edge in boundary-preserving canonicalization

A patch scanned only U+0020 in boundary-preserving mode instead of scanning U+0020 and U+00A0. Both motivating target assertions passed and the inc-275 cases passed, but full matrices regressed heavily:

- delete compare failures: 17 -> 20;
- forwarddelete compare failures: 19 -> 23;
- insertText: 16 compare failures around existing NBSP whitespace.

This confirms that canonicalization across adjacent NBSP is required by current editing behavior. The hard-edge model is refuted.

## Experiment 3: use standard canonicalization for deletion paths

A patch changed delete/forwarddelete and/or delete-the-selection back to boundary-unaware canonicalization while retaining the all-NBSP guard. Results were inconsistent and still incorrect:

- with selection boundary-preserving retained, the forward target became `foo<span>&nbsp;</span>&nbsp;bar` rather than preserving the ordinary space;
- with selection canonicalization reverted too, the backward target regressed to `foo<span> </span>&nbsp;bar` and the inc-275 backward case regressed.

Thus the boundary-preserving deletion path is load-bearing, but its current replacement behavior is not simply a scoping bug.

## Conclusion

All three simple canonicalization hypotheses are refuted. The next dig must derive exact before/after transformation traces for the whitespace sequence at each canonicalization point rather than trial-and-error scoping changes. In particular, forward deletion needs a mechanism that canonicalizes the deletion target without rewriting the already-visible ordinary space after the inline boundary into NBSP.

The working tree was reverted; no production code change is retained.
