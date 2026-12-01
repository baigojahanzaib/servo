# Inc 60 — activate event fires at activation time, not worker boot

## Defect
`dispatch_activate` was called at worker boot immediately after `dispatch_install` — the activate event fired before installation even began, inverting the spec ordering that real PWAs rely on for cache cleanup (`activate` handlers delete old-version caches after the new one is populated in `install`).

## Fix
- `ServiceWorkerScriptMsg::DispatchActivate` variant; the worker dispatches the activate event on receipt.
- Boot-time dispatch removed; the manager sends `DispatchActivate` in `try_activate` at the point activation actually completes.
- Restored (respawned-after-restart) workers correctly never re-fire activate — they are placed directly in the active slot without activation.

## Verification (fresh profile, live worker)
Beacon ordering: `INSTALL-START → WAITUNTIL-DELAY-DONE → SW-ACTIVATED → PAGE-SEES-ACTIVE` — the full spec chain: install event runs, its waitUntil promise (1.5s delayed) settles, THEN activate fires, THEN the page observes `reg.active`. Zero panics. Combined with #355 this makes the install→activate lifecycle spec-ordered end-to-end.

## Harness lesson
The waittest harness is only valid on a FRESH profile: with a persisted registration the worker is restored directly active, so `PAGE-SEES-ACTIVE` fires immediately and activate correctly never re-fires — mimicking a gating regression. Delete the profile dir between runs.
