# inc-526: correction — editing subtest-ini expectations ARE honored

Supersedes the "editing subtest-ini honoring gap" section of the inc-520
appendix and the disclosure notes in #1387/#1388/#1390/#1393.

## The misreading

The inc-520 dig concluded that subtest-level ini expectations are not
honored at runtime for editing multi-variant testharness files, based on
raw-log analysis: subtests with ini entries showing FAIL status had no
`expected` field in the raw log.

**That premise was a misreading of mozlog semantics.** Per mozlog's
logtypes contract, the `expected` field of a `test_status` event is
"absent if the subtest got the expected status". An expected-FAIL subtest
that fails correctly records `status: FAIL` with NO `expected` field —
the absence is the honoring, not evidence against it.

## The verification (2026-12-13)

Runtime instrumentation of `wpttest.expected()` during a live run of
`editing/run/insertorderedlist.html?1001-last`:

- `_test_metadata` is correctly attached to variant test objects
- `get_subtest(name)` resolves: all 82 ini subtest entries in the variant
  match exactly (`exact=True` for every entry)
- byte-identical names between ini keys and harness-reported subtests

Decisive log-level correspondence in the insertlists measurement: all 193
FAIL-without-expected-field subtests are exactly the ini entries (209
entries total; the remaining 16 correspond to the unexpected-pass
population produced by not-yet-stripped stale entries at measurement time).

## Consequences

- Editing regression accounting was never broken. Expectation inis are
  load-bearing suite-wide, including editing.
- The editing harvest (#1389) and per-fix ini updates are correct and
  meaningful bookkeeping as written.
- There is no harness-ini dig to prioritize; the item is off the board.
- `mach update-wpt`'s occasional silent non-writing behavior observed
  during the justify/formatblock arcs should be re-evaluated under the
  corrected understanding before assuming it is a bug.

The pass-rate measurements quoted throughout the editing arc were raw
PASS/total counts and are unaffected by this correction in either
direction.
