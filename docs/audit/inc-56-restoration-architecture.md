# Audit increment 56 — registration restoration architecture (dig complete)

## The wiring map

- Constellation spawns per-origin SW managers LAZILY, on the first job
  (register/update) for that origin (constellation.rs:2771 Entry::Vacant).
- On spawn the manager registers its mediator channel into net's sw_managers
  (CoreResourceMsg::NetworkMediator) — that's what makes interception possible.
- Workers spawn inside the install flow; registrations live only in the
  manager's memory.

## Why restoration is three pieces, not one

1. **Persisted record** (easy): manager writes scope+script_url+state to a
   per-origin file in the profile on lifecycle transitions; loads it at
   startup. Records are tiny; format trivially serde.
2. **Navigation-time manager spawn** (the architectural piece): offline-first
   requires interception on the FIRST navigation to an origin — before any
   register() call, so the lazy per-job spawn never fires. The constellation
   must spawn-or-restore the manager when a pipeline/document for that origin
   is created. Hook point: pipeline creation in constellation. Gate: only when
   a persisted registration file exists for the origin (cheap existence check,
   avoids manager-per-site explosion).
3. **Lazy worker spawn** (the subtle piece): a restored registration is
   active-but-threadless. Workers are OS threads — they never persist; spec
   cold-starts them on demand. The manager needs a spawn-on-first-interception
   path that skips install (script already installed, activate already fired —
   well, spec fires activate again on restart? No: spec's worker lifecycle on
   browser restart is implementation-shaped; the pragmatic correct behavior is
   spawn-and-run without install/activate events since those lifecycle events
   already happened pre-restart).

## Sizing confirmation: multi-session

Piece 2 touches constellation pipeline creation (core architectural surface);
piece 3 is a new lifecycle path in the manager. Each individually lane-scale;
together a solid multi-session arc. Prerequisite verification infra already
exists (the capstone harness + same-config relaunch pattern from the cache
persistence verification).

## Interim pragmatic alternative worth considering

A cheaper 80% option: persist registrations and restore them WHEN THE MANAGER
SPAWNS FOR ANY REASON (i.e. hook restore into manager startup only, skip the
constellation navigation hook). Effect: offline-after-restart works from the
first register() call onward — which happens automatically because real PWA
pages call register() on every load! The only broken case: navigation while
fully offline before the page loads — but the page itself loads from cache
only via interception... circular. Hmm — no: the page load IS a navigation,
needs interception to be served from cache. So the interim option does NOT
deliver offline-after-restart for the shell. It does deliver everything else
(updated content caching, subresource interception after shell load). Honest
assessment: partial value; the constellation hook is what makes the promise
real. Recommend doing it properly or not at all.
