# Audit increment 153 — `clients.claim()` scoping: unimplemented subsystem, not a wiring bug

## Finding

inc-140 documented `clients.claim()` not setting `controller` as a spec-edge
deviation. Scoping dig post-#530: the `Clients` interface **does not exist at
all** — `ServiceWorkerGlobalScope.webidl` has the attribute commented out
(`//[SameObject] readonly attribute Clients clients;`), and there is no
`Clients.webidl`. What looked like a wiring bug is an unimplemented subsystem.

## Size estimate

Implementing `Clients` properly requires: a new `Clients`/`Client` object pair
in the SW global scope, cross-process enumeration of controlled clients
(constellation-mediated — client pipelines live in other script threads),
`claim()` semantics with controlleeship transfer, `postMessage` routing
backchannel, and `controllerchange` events on containers. That is a multi-day
subsystem, not a lane-scale wiring job — **architectural-tier, recommended
deferred** until a concrete site-breakage class is attributed to it (none
currently known: the offline capstone passes without it; most real apps use
`skipWaiting` + reload rather than depending on immediate `controller`).

## Honest status of the SW surface after #530

Working end-to-end verified: register, install, activate, ready, fetch
interception, cache storage full surface. Documented deviations:
`Clients`/`claim()` subsystem absent (this increment), `skipWaiting` promise
resolves early (fire-and-forget usage unaffected), `respondWith` rejection
falls back to network instead of synthesized error. None currently block the
offline-app class. **SW row: verified-core, deviations documented.**
