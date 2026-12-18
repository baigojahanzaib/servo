# inc-521 round-3 validation — inc-522 (servo#1266) + inc-523 (servo#1267) on merged inc-521

Combined build: feather-engine tip 107327c0ab6 + inc522-webdriver-caret 9db069c0 + inc523-selectall 2da21c62.

## Verdict: inc-523 clear; inc-522 carries a real regression class.

## Protocol results
1. Compilation: clean — combined and inc523-only verified, zero warnings on PR-touched files.
2. Nine new regression tests: 9/9 PASS (mozilla-newtests-round3-combined-bodyfixed.json). Caveat: as written, both files hit the pre-existing servo testharness artifact `document.body is null` for head-only-script documents (aswritten json preserves the verbatim failure). Feature behavior validated with explicit-body copies; artifact is orthogonal to the PRs.
3. Target assertion CONVERTED: "Actions other than deletion should have current selection as target ranges" PASS (targetranges-round3-combined.json). Round-2→round-3 input-events comparison: zero regressions, +2 fixes (the assertion plus its cascade NOTRUN).
4. All 957 round-2 conversions preserved exactly; 958 total FAIL→PASS vs inc-520 baseline (compare-input-events-round3.txt).
5. Zero new regressions in input-events and selection (compare-selection-round3.txt — sole delta is FAIL→MISSING cascade noise). **editing/ has 20 real regressions — see below.**
6. Existing WebDriver/editing tests: the regression cluster below is exactly the existing-suite impact.

## The inc-522 regression (20 deterministic PASS→FAIL in editing/)

Attributed by isolation: inc521-only passed all 20 (round-2 artifacts); combined fails deterministically in isolated rerun (editing-regression-isolated-combined.json); inc523-only isolated build passes (editing-inc523only-isolated.json). Delta is exactly inc-522.

### insert-space-at-beginning-of-wrapped-line.html (8 subtests)
Verbatim: `assert_equals: expected "123456789- XY" but got "123456789-XY "` — the typed space lands at text end instead of the caret position the test set. The caret-end initialization appears to override programmatically-set selection.

### delete-in-child-of-html/head.tentative.html (12 subtests)
Verbatim: `assert_in_array: The <div> elements should be merged value "<head><title>iframe</title></head><body><br></body><div>abc</div><div>def</div>" not in array [...]` — deletion never lands; same caret-not-where-the-test-put-it shape.

Both clusters are keyboard-typing/deletion paths consistent with the caret-end initialization mechanism. Whether the correct fix is in the caret logic (must not clobber explicit programmatic selection) or in test expectations is the implementation owner's call.
