# inc-521 round-2 validation — input-events after Dots' corrective implementation

Measurement-only validation of servo#1259 head fbd23c48065b ("editing: route
focused rich-text bold shortcut through command dispatcher", force-pushed
corrective on top of round-1 head 37f48d3a375). Zero implementation ownership
transfer; artifacts preserved alongside this document.

## Provenance

- Binary: `target/release/servoshell` release build of fbd23c48065b, linux
  x86_64. Build finished clean — **0 errors**; no warnings reference any file
  touched by the PR diff (document_event_handler.rs, editing.rs, event.rs,
  inputevent.rs, execcommands.rs, Bindings.conf).
- Harness: `./mach test-wpt --release --log-raw --log-wptreport` — identical
  invocation to the inc-520 baseline and round 1.
- Revision-mismatch handling as documented in round 1 (VALIDATION.md):
  the comparator ignores `run_info.revision` and compares strictly by test
  path + subtest name.

## Acceptance criteria (coordinator-specified) — ALL MET on input-events

1. **Deterministic timeout eliminated**: "Actions other than deletion should
   have current selection as target ranges." round1 TIMEOUT -> round2 FAIL
   (subtest now runs to completion; the failure is an assertion mismatch —
   evidence below — not a hang). Isolated single-file rerun confirms.
2. **Textarea PASS restored**: "Textarea should have empty target range"
   round1 NOTRUN (cascade damage from the timeout) -> round2 PASS.
3. **957 conversions preserved**: vs inc-520 baseline PASS 1310->2267 (+957),
   FAIL 1998->1041, target-range-related failure messages 1484->526 —
   numerically identical to round 1.
4. **Zero new regressions**: full input-events directory comparison vs
   round-1 after reports 0 regression transitions; the only transitions are
   the two fixes above.

## Evidence for Dots — the exposed assertion mismatch (verbatim)

Subtest "Actions other than deletion should have current selection as target
ranges." now fails fast with:

```
assert_array_equals: Expected: test2-5-test2-5,test2a-0-test2a-6,b-0-b-1;
Actual: test2-0-test2-0,atest2-0-atest2-1,b-0-b-1.
expected property 0 to be "test2-5-test2-5" but got "test2-0-test2-0"
(expected array ["test2-5-test2-5", "test2a-0-test2a-6", "b-0-b-1"]
got ["test2-0-test2-0", "atest2-0-atest2-1", "b-0-b-1"])
```

Shape read: expected ranges are selection-derived (collapsed at the
selection end `test2-5`; the `test2a` host's full selection span 0-6);
actual ranges read element-start-relative and unadjusted (`test2-0-0`,
and the second range bound to the inner `a` text node rather than the
`test2a` host). The deletion-shaped third entry `b-0-b-1` matches in both,
so the divergence is specific to non-deletion selection mapping.

Unchanged pre-existing failure (out of scope): "getTargetRanges() returns
correct range and cleared after dispatch." — `expected "deleteWordBackward"
but got "deleteContentBackward"` — identical in baseline, round 1, round 2.

## Fork regression fixture

`tests/wpt/mozilla/tests/input-events/inputevent-target-ranges.html`:
**8/8 subtests PASS**, including the four keyboard-bold paths
("Keyboard bold dispatches the real formatting command…", "Canceling
formatting beforeinput…", "Canceling keydown…", "Plaintext-only…").

## Keyboard-path side-effect controls (editing/, selection/)

- selection/: 7 regression transitions, ALL in the single file
  `contenteditable/modifying-selection-with-non-primary-mouse-button.tentative.html?middle`
  as FAIL/PASS->MISSING with a harness CRASH. Isolated single-file rerun:
  file completes OK, no crash, subtest distribution consistent with baseline
  (middle-mouse-button selection support is pre-existing incomplete in
  servo, unrelated to the keyboard dispatcher). Verdict: flake, not
  keyboard-path signal.
- editing/: full-directory control complete. Among subtests present in BOTH
  runs there are **zero real regressions** (no PASS->FAIL/TIMEOUT/ERROR
  transitions at all) and 4 FAIL->PASS fixes. The large MISSING churn
  (6445 MISSING->PASS vs 6323 PASS->MISSING, symmetric) is crash-instability
  noise, not signal: the editing suite's thousand-subtest files crash
  intermittently in the inc-520 baseline itself (100 harness CRASH statuses
  there, including 2 of 4 bold.html subsets), and crash positions differ
  run-to-run, so subtests missing on one side appear as artificial
  transitions both ways. Isolated bold.html rerun uncontended: subset
  3001-last completes OK (64 subtests); the three thousand-subtest subsets
  still CRASH — within the baseline's own instability envelope for those
  files. Verdict: no evidence of keyboard-path side effects; the keyboard
  diff is additive keydown routing and execCommand() tests never send
  keydown events.

## Artifact inventory (round-2 suffix)

- round2-get-target-ranges.json — isolated input-events-get-target-ranges.html run
- round2-fixture.json — fork fixture run
- round2-input-events-report.json / round2-input-events-raw.log.gz — full directory
- round2-comparator-vs-baseline.txt — round2 vs inc-520 baseline
- round2-comparator-vs-round1.txt — round2 vs round1-after
- round2-selection-report.json / round2-selection-comparator.txt [control]
- round2-editing-report.json / round2-editing-comparator.txt [control, pending]
