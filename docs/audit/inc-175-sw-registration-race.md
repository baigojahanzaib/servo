# Audit Increment 175 — service-worker registration race: repro rig + characterization

Follow-up to inc-174 (telegram blank). The wedge has been **reproduced locally**
and characterized as a race.

## Repro rig (in feather work/idbtest, portable)

- `swreg2.html` + `sw2.js`: registers a service worker using the Cache API in
  install (`caches.open().addAll()`), `clients.claim()` in activate, and a
  cache-first `respondWith` fetch handler, padded to ~40KB.
- Serve on any localhost port, probe with vishot.

## Characterization — it is a race, not deterministic content

Scoreboard with byte-identical repro content, fresh profile each run:
- original run: **wedged** (register never resolved, getRegistration hung)
- 4 subsequent fresh-port runs: **all resolved cleanly** (`register:RESOLVED`,
  `getreg:resolved:active`)

Same bytes, different outcomes — timing-dependent. Frequency in these small
samples is low (~1 in 5), but real-world service workers are far larger and
spend longer in the installation danger zone, and telegram reproduces the
wedge consistently in practice.

## Eliminated triggers (each tested in isolation on clean origins — all pass)

- Cache API usage alone — resolves
- `clients.claim()` alone — resolves
- cache-first `respondWith` fetch handler alone — resolves
- the full combination without padding — resolves
- large (40KB) script size alone — resolves
- the update path was NOT tested (the vishot harness uses a unique USERNAME
  profile per boot, so every probe is a fresh-profile first-time install;
  testing updates requires a persistent-profile harness variant)

## Architectural amplification confirmed

When one registration wedges, subsequent service-worker operations on that
origin queue behind it and never complete — observed directly in the first
bisect round: after sw2 wedged on its origin, even trivial variant
registrations on the same origin hung, while the same variants on clean
origins resolved. A single wedged job poisons the origin's whole SW pipeline.

## Dig plan refinement for the fix session

1. The race lives in the registration/install job machinery — candidates:
   the install event dispatch + waitUntil completion handshake, the cache
   storage write completing after/before the job expects, or the job-queue
   wake-up path. `components/script/dom/serviceworker/` + the constellation
   SW manager are the audit surface.
2. Stress repro: CPU busy-loops + repeated registration runs to raise wedge
   frequency for measurement (pattern proven in the microsoft crash dig).
3. Persistent-profile harness variant to additionally probe the update path.

## State

telegram remains blank on the tip binary. No code change yet — this increment
is the repro rig + characterization that makes the fix session tractable.
