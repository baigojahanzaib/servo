# Audit increment 38 — cache-fix behavioral verification attempt: synthetic repro non-discriminating

Date: 2026-12-01. Follow-up to inc-34 / servo#298 (merged).

## What was tested

Synthetic reproduction of the drop-abandonment hole:
- drip server: cacheable (`max-age=3600`) JS resource, 4028 bytes,
  chunked over ~4s with Content-Length
- pageA: starts loading it as a `<script>`, then navigates away at t=1.2s
  (mid-drip — the consumer-side document is destroyed mid-stream)
- pageB: fetches the same URL, reports length + start/end markers + verdict

Run on both binaries with fresh profiles:
- **post-fix** (debug build with servo#298): `len=4028 hasA=true hasEnd=true
  verdict=FULL-CONTENT`
- **pre-fix** (release binary built 09:59, predates the fix):
  `len=4028 hasA=true hasEnd=true verdict=FULL-CONTENT` — identical

## Verdict: non-discriminating harness

The poison did NOT reproduce even on the pre-fix binary, so this harness
cannot verify the fix. Candidate explanations:

1. **The navigation-away path may not hit the modelled cancellation arm** —
   top-level navigation teardown may cancel subresource loads through a
   different sequence (e.g. the fetch cancellation signal never reaching
   the loader before the net task is torn down, or the entry never being
   inserted because the response was incomplete at teardown).
2. **Cache insertion timing**: the entry may only become visible to the
   second fetch after completion commit — an incomplete entry may be
   evicted with the document teardown regardless of the aborted flag.
3. **The original 100% repro involves a different resource type or trigger**
   — the documented repro steps live in coordinator-side artifacts not in
   lane docs; the lane's synthetic guess (script subresource + navigation)
   may simply not be the hole's shape.

## Honest status of the #298 fix

- Mechanism-level correctness: unchanged — the fix is strictly additive
  protection (writes the same flag value the consumer path would write,
  earlier and unconditionally). It cannot regress anything.
- Behavioral verification: UNVERIFIED against the true repro. The fix's
  value rests on the code-reading chain in inc-33/inc-34, not on
  reproduction. If the original repro steps surface, verification is a
  10-minute harness run — both binaries and the drip-server harness are
  documented here.
- Residual possibility: the hole as modelled may not be the actual poison
  source — in which case the true mechanism is still open and the original
  repro steps are the essential missing input.

## Harness artifacts (for reuse)

- `/tmp/restylebench/dripserver.py` — threaded drip server on :8912,
  chdir-serves /tmp/restylebench, 400ms/chunk pacing
- `/tmp/restylebench/pageA.html` / `pageB.html` — navigate-away-then-refetch
- Run pattern: fresh XDG_DATA_HOME per run (cache isolation), copied seeded
  config to skip onboarding
