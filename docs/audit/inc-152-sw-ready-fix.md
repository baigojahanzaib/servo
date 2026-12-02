# Audit increment 152 — `ready` root-caused and fixed; offline capstone passes end-to-end

## Root cause

`navigator.serviceWorker.ready` never resolved after a fresh registration
(inc-140/142's surviving dig). Reading the implementation: `maybe_resolve_ready`
was only invoked on three paths — the `register()` job result, `getRegistration`,
and `getRegistrations` — each checking `active_worker.is_some()` **at that
moment**. For a fresh registration the worker is still `installing` when the
job resolves, and nothing re-checked when activation later completed. The
`UpdateWorkerState` propagation path (`GlobalScope::update_service_worker_state`)
correctly advanced the registration's slots (probe: `active.state` reached
`activated`) but never notified the container.

## Fix

`ServiceWorkerContainer` now registers itself in the global scope at
construction, and `update_service_worker_state` re-invokes
`maybe_resolve_ready` when a worker transition to `activated` lands in a
registration — matching the spec invariant that `ready` resolves once a
registration has an active worker, whenever that happens.

## Verification (live, debug build, focus-managed Xvfb harness)

Probe `swdiag.html` (registration state snapshots at 1/2/3s):

- pre-fix: `reg|r0:installing|t1:activated` — `READY` **never appears**
- post-fix: `reg|r0:installing|READY|rd:activated` — resolves correctly

Capstone `offline.html` (inc-142 harness): pre-fix `load|registered` then
nothing; post-fix:

```
load|registered|ready|asset:FROM-CACHE-SHELL|ctrl:no
```

The fetch is intercepted and served from the cache — **the full offline-app
loop now works end-to-end in feather**. `ctrl:no` remains the one documented
deviation (`clients.claim()` not setting `controller`, inc-140).

## Harness note

The timer-freeze half of inc-142's wedge was already refuted as an Xvfb
focus-throttle artifact (inc-142 correction, #527). This increment closes the
surviving half. The offline-readiness stack (SW lifecycle + interception +
cache storage) is now verified working end-to-end.
