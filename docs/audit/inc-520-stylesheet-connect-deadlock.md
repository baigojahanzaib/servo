# inc-520: stylesheet-connect storm deadlock (css-view-transitions crash cluster)

## Summary

`css/css-view-transitions/parsing/pseudo-elements-invalid.html` (675 subtests)
CRASHes the browser in WPT runs: the browser stops responding entirely and the
webdriver harness times out. Root-cause digging established the crash is **not
view-transitions specific, not selector specific, and not deterministic**: it is
a lost-wakeup style deadlock in servo's event plumbing triggered by connecting
many `<style>` elements, independent of anything the test is actually testing.

## Minimal reproduction

```html
<!doctype html><body><script>
for (let i = 0; i < 675; i++) {
  const s = document.createElement('style');
  document.body.append(s);   // empty sheets, zero rules — sufficient
}
</script></body>
```

~100 iterations complete; ~300+ deadlock. Deterministic at 675 on an idle
machine (3/3 reproductions). The same deadlock reproduces with rules inserted
via `insertRule` on detached sheets (what the WPT test does), with valid or
invalid selectors, attached or detached elements — the common necessary
ingredient is the stylesheet-connect lifecycle itself. Control: 675 `<div>`
appends complete fine.

## Evidence chain

- gdb on the deadlocked process: **every thread idle** — script thread parked in
  the outer `recv` of `handle_messages`, constellation parked in `select`,
  style/layout/webrender worker pools cold, zero CPU, flat RSS. No thread is
  executing or blocked inside application work: classic lost wakeup — the event
  that would resume the pipeline never arrives (or was never sent).
- querySelector with every invalid selector the test uses (including
  `:not()`/`:has()` pseudo-element combinations): throws correctly, no hang.
- insertRule with the same selectors: throws correctly, no hang.
- 675 repetitions of one-shot insertRule into a single reused sheet: 10ms total.
- **Not campaign-introduced**: the file CRASHed in the full-wpt runs of
  2026-12-05 and 2026-12-09, passed 675/675 in the 2026-12-11 post-sync
  measurement, CRASHed again 2026-12-12. Intermittent across runs — scheduling-
  dependent race, previously mis-attributed as a deterministic campaign
  regression in the measurement audit.
- Bisect-by-build is impractical: verdicts are noise at this intermittency, and
  each step is a 20-90 minute build.

## Assessment

The trigger is generic: any real-world page that programmatically connects
hundreds of stylesheets (CSS-in-JS runtimes do exactly this) can deadlock the
browser. The defect lives in the stylesheet-registration → style-invalidation →
event-loop plumbing, upstream-inherited (the campaign never touched
htmlstyleelement/stylesheet machinery). Root-causing requires concurrency
archaeology in the script/constellation/paint messaging graph — realistically a
multi-day lane with race-verification uncertainty at the end.

## Disposition

Quarantined: the file is marked expected-CRASH in wpt metadata so harness
accounting is honest, and this document banks the reproduction and evidence.
Revisit if the joint re-costing prioritizes stability archaeology over
conformance mass — the minimal repro is the starting point either way.


## Resolution (fixed)

Root cause identified and fixed. The deadlock was a lost wakeup in the script
thread's task-queue plumbing, in the interaction between the event-loop drain
cap (`MAX_DRAIN_PER_TURN = 64` in `handle_messages`) and the two-stage task
queue in `components/script/tasks/task_queue.rs`:

1. Burst task floods (here: 675 `load` events queued by the style connects in
   a single task) are drained from the channel into the task queue's internal
   buffer by `take_tasks`, but the event loop pops at most 64 per turn.
2. The remaining tasks sit in the buffer, no longer in the channel. The
   deferred-message slice drains to empty, ending the turn.
3. The next turn sees an empty deferred queue and enters the blocking
   `ScriptThreadReceivers::recv`, whose `crossbeam_channel::Select` watches
   only the channel port — not the buffer. With the channel empty (everything
   already drained into the buffer) and no further sends incoming, the select
   parks forever. Every buffered task, including the `DOMContentLoaded` /
   `load` chain, is stranded unprocessed: the page never finishes loading and
   (in the webdriver harness) the browser becomes unresponsive.

This also explains the count-dependence (a flood must exceed the per-turn
drain cap within a single turn — small counts never strand anything) and the
intermittency (timing-dependent how many messages land per turn).

Fix: `ScriptThreadReceivers::recv` now pops any buffered task before entering
the `select`, so the thread can never park while buffer work is outstanding.

Verified: the minimal reproduction passes 10/10 runs (previously reliable
hang), the task-completion chain (`DOMContentLoaded` → `load` dispatch) runs
to completion under instrumentation, and the quarantined WPT file passes
675/675 with zero unexpected results in the harness. The quarantine
expectation is removed in the fix PR.

## Appendix: editing subtest-ini honoring gap (parked dig, 2026-12-12)

While validating the justify commands implementation, a harness-wide
behavior surfaced: subtest-level ini expectations are not applied at
runtime for editing multi-variant testharness files (`editing/run/*`),
even though the metadata resolution chain works when simulated
standalone:

- Verified with the untouched `forecolor` suite: its long-standing
  ini entries (upstream-authored, correct canonical format) surface as
  expected-PASS failures at runtime.
- Verified entries written by `mach update-wpt` itself are likewise not
  honored on the very next run: identical 118 failing subtests across
  two consecutive runs, all present in the ini byte-exactly, all report
  expected=None at runtime.
- Standalone simulation of the lookup chain (`manifestexpected.get_manifest`
  → `get_test` → `get_subtest` → `expected`) resolves correctly: the same
  ini, test name and subtest name produce `expected: FAIL`.
- The wpt manifest enumerates the subset-test variants as individual test
  ids (`editing/run/justifycenter.html?1-1000`, timeout long), consistent
  with ini section naming.

Implication: the divergence is in the runtime harness wiring (executor or
testrunner path), not the metadata format or the lookup logic. Raw
pass-rate measurement is unaffected; regression accounting for editing is
noise-blind harness-wide, pre-existing. Non-editing suites do honor
subtest expectations (svg/types unexpected-pass noise when conversions
landed), so the gap is specific to either query-string-variant test ids or
the editing suite's extreme subtest counts. Unresolved; worth a focused
dig if the editing lane is committed to.
