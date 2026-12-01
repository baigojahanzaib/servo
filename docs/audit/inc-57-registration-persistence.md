# Audit increment 57 — registration persistence implemented + verified

## Verified end-to-end (zero panics)

Run1 (fresh profile): register → install → activate → populate → navigation
intercepted. Browser killed. Run2 (same profile): registration restored from
disk, re-register() re-spawns the worker directly into the active slot,
`reg.active` observed page-side, navigation intercepted again. Fresh-install
regression run: full chain clean.

## What it took — three interacting defects, none obvious

1. **Self-interception deadlock** (the deep one): a respawned worker is placed
   in the active slot immediately, but its own script load happens during boot.
   Interception matched the script fetch to the registration and forwarded it
   to the very worker thread blocked waiting for that script — circular wait,
   silent. Fix is spec-exact: service worker script fetches use
   service-workers-mode "none" (spec's fetch-a-service-worker-script), so they
   are never intercepted. One line, load-bearing.
2. **Registration objects never populated their active slot at creation** —
   the pre-existing `TODO: 2.8` in get_serviceworker_registration. In the
   normal flow this is masked because activation propagates AFTER object
   creation; a restored worker activates before the object exists, so the slot
   would have frozen empty forever. Implemented steps 2.7/2.8 — spec-correct
   and race-independent.
3. **Drop panics for threadless registrations** — the registration Drop impl
   `.expect()`ed thread handles; restored registrations have none until
   respawned. Made teardown threadless-tolerant.

## Design recap (deviates from inc-56's prediction — cheaper)

The feared architectural piece — synthesizing ScopeThings for lazy spawn —
evaporated: real PWA pages re-register on every load, and the re-register job
CARRIES valid scope things. Respawn reuses them. What remains unavailable:
fully-offline cold start (the first navigation after restart can't be
intercepted because no manager exists until the first job — the constellation
hook from inc-56). Everything after the shell's first load works, including
offline subresources and later navigations.

## Persistence format

`<config_dir>/serviceworkers/<sanitized-origin>/registrations.bin` — bincode
Vec<(scope, script_url)>, rewritten atomically on activation/unregistration.
Only active-or-restored registrations persist; transient install states don't.
