# Audit increment 55 — registration persistence + update-flow dig

## The gap (now the top SW item)

Registrations live in a per-origin in-memory HashMap in the service worker
manager (serviceworker_manager.rs:231) — nothing survives restart. Consequences
observed in the persistence verification runs: install refires on every browser
launch. With CacheStorage persistence landed (#349), cache content survives but
the worker itself does not — offline-after-restart still fails because no
worker exists to intercept.

## Two separable sub-arcs

1. **Registration persistence** (smaller, self-contained): serialize
   registration records (scope, script url, state) — the same bottle/client-
   storage infrastructure used for cache persistence applies. On startup,
   restore registrations so navigation interception works offline immediately.
   The active worker must be re-spawned lazily on first interception (workers
   are threads; they don't "persist" — the spec cold-starts them on demand
   anyway, so this is spec-shaped, not a hack).
2. **Update flow** (larger): spec update algorithm on re-register — byte-compare
   the script, install+waiting lifecycle for changed scripts, controllee
   tracking for the no-controlled-clients activation gate. The manager has the
   deferral points documented (serviceworker_manager.rs:447-456).

Do persistence first: it makes offline-after-restart real, and the update flow
builds on the restored-registration machinery.

## Arc status note for the coordinator

The SW arc's lane-scale items are now exhausted — everything remaining
(registration persistence, update flow, clients API cross-thread enumeration)
is multi-session structural work. Recommendation: registration persistence is
the highest-value single next item (offline-after-restart is the visible
PWA promise); alternatively the audit frame offers a lane switch back to
scoreboard reds (item 4) now that SW is substantively complete.
