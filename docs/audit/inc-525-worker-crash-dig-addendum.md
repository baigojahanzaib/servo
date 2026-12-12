# inc-525: crash-rate dig — the +516 crash delta is measurement-load artifact

Follow-up to inc-524 (2026-12-13), correcting its negative-signal assessment.

## Verdict

The audit's "overall crash incidence rose 741 → 1257" reading is dominantly
**measurement-load interference**, not a binary regression. The evidence
chain:

1. **Quiet-box batch test**: 40 files that ALL crashed in the measurement
   were rerun as a batch on the truly quiet box (no concurrent builds):
   37 OK, 1 CRASH, 2 ERROR. Crash rate collapsed from 100% to 2.5%.
2. **The persistent crashers are pre-existing**: orthogonal-flex-item-crash
   (`unreachable` in row flex intrinsic sizing, layout.rs:427) and
   idbcursor-continuePrimaryKey sharedworker CRASH reproduce deterministically
   on BOTH the baseline pinned binary (c013543534f1) and the post-fix pinned
   binary — they are upstream-inherited crash bugs, not campaign regressions.
3. **Worker crashes never reproduce in isolation or small batches**: 0
   crashes across repeated parallel batch runs of the exact files that
   crashed in measurement.
4. **Invalidated control**: the audit's "quiet-control shard 3" was not in
   fact quiet — conformance-lane builds overlapped all three shards. The
   uniform crash-rate-across-shards observation therefore does not exclude
   environmental causation.

## Structural mechanism (why the distribution looked systemic)

servoshell runs WPT with `--hard-fail`: a panic in ANY thread aborts the
whole browser process, failing whatever test is in flight. Crash victims
are therefore selected by duration-weighted bad luck, not by defect
locality — which explains the diffuse cross-suite distribution (IndexedDB
workers, WebCrypto, speculation-rules, ai/) without any subsystem-specific
defect. Under heavy build load, slow tests (worker variants, crypto) are
disproportionately victimized because machine stalls stretch the windows in
which they are in flight.

## What remains genuinely actionable

- The pre-existing deterministic crashers are real upstream bugs worth
  fixing on their own merits (orthogonal flex intrinsic sizing
  `unreachable`; sharedworker IndexedDB crash) — but they are not campaign
  regressions and were mispriced in the audit.
- A small genuine crash-rate delta cannot be excluded by this dig, but the
  mass of the +516 is environmental. Any future measurement MUST run with
  the box otherwise idle; both the baseline and the inc-524 measurement ran
  under concurrent build load, so their precision is limited in both
  directions.
- The webdriver dispatcher `unreachable` (actions.rs — session().unwrap())
  observed once in the measurement log is a genuine robustness bug in the
  webdriver layer: a mid-session panic there can cascade-fail in-flight
  tests. Worth hardening independently.

## Correction to inc-524

The inc-524 section "Negative signal: overall crash incidence rose" should
be read with this addendum: the measurement-audit conclusion that the
inc-520 event-loop fix might have exposed latent worker races is NOT
supported by the discriminant evidence. The leading explanation is
measurement-load artifact on both runs.
