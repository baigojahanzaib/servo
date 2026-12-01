# Audit increment 59 — waitUntil lifetime semantics implemented + verified

## The gap

`ExtendableEvent.waitUntil` was a no-op stub — promises collected nowhere,
install completion driven purely by constellation state-propagation timing.
Activation raced install-time cache population: the canonical
`waitUntil(cache.addAll(...))` pattern could activate the worker before its
writes landed. Small fast caches (the capstone's single file) masked it;
real asset lists would intermittently fail.

## Implementation

- ExtendableEvent collects waitUntil promises into a Heap-wrapped (GC-traced)
  list, drained by the dispatcher after dispatch.
- dispatch_install attaches settlement handlers; when every promise settles,
  the worker signals `InstallEventSettled` to its manager directly (the
  existing swmanager_sender channel — no constellation surgery needed).
- The manager conjuncts: activation proceeds only when BOTH the
  constellation's FinishInstall (propagation timing) AND the worker's
  InstallEventSettled have arrived, in either order.
- Non-promise waitUntil values count as immediately settled (spec wrapping).
- Deviation documented in code: rejection marks state but doesn't yet fail
  installation — the completion ORDERING is the correctness fix; failure
  semantics are follow-up.

## Verified

Delay-discriminated test (waitUntil a 1.5s timer): WAITUNTIL-DELAY-DONE
strictly precedes PAGE-SEES-ACTIVE — pre-fix activation would complete in
milliseconds. Regressions: full app-shell capstone chain passes on fresh
profile AND on restarted browser, both with NAV-MATCH-RESOLVED hit=yes —
the strongest verification yet of the whole SW stack.

## SW arc status

Every load-bearing piece of the offline-first PWA pattern is now correct:
registration+persistence, install/activate events with waitUntil lifetime,
fetch interception with spec-real requests, respondWith all forms,
byte-fidelity, full CacheStorage surface with persistence. Remaining documented
gaps are all enhancement-shaped: install-failure-on-rejection semantics,
update-registration flow (version bumps), activate-event timing correctness
(fires at boot rather than at activation — cosmetic for most apps),
fully-offline cold start (architectural, inc-58), clients API.
