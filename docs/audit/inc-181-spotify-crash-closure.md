# Increment 181 — spotify crash CLOSED: verified fixed end-to-end

## Verification (debug binary, post-fix feather-engine a159d98f5a8)

3/3 launch trials of open.spotify.com survive 20+ seconds with zero crashes — pre-fix reproduction was ~2/3 trials dying to whole-process SIGSEGV within seconds of load start.

## The complete defect (for the record)

Two compounding defects in the service worker install/activate paths, both in the `waitUntil` promise lifetime handling:

1. **GC write-barrier invalidation** (the process killer): `Heap` cells were `.set()` on the stack then moved into a Vec, and Vec growth re-moved them — SpiderMonkey's post-write barrier records the containing cell's address at set-time, so every barrier pointed at dead memory. The promise values escaped GC tracing and were collected or compacted away; reading them afterwards crashed inside `JS::IsPromiseObject` on the service worker thread. Single-process architecture meant one SW thread's crash killed the browser. Fixed in #584 by Box-indirecting the storage (allocation address stable for the value's lifetime). The invariant was already documented in `CachedFrozenArray` — the SW implementation pre-dated or missed it.

2. **Spec-violating promise assert** (the thread killer): every object passed to `waitUntil`/`respondWith` was fed to `Promise::new_with_js_promise` which asserts promise-ness — spec-legal non-promise input (thenables, plain objects) panicked the SW thread. Probe-verified pre-fix, fixed in #581 by discriminating instead of asserting.

## Blast radius beyond spotify

Any service-worker-installing site with enough early GC pressure was at risk of whole-process death during install — the crash class is now dead engine-wide, not just for spotify. This was the strongest argument yet for the multiprocess arc: the defect was small, the blast radius was total.

## Lessons banked

- mozjs `Heap<T>` must be set in final memory position; Box-indirect anything Vec-held (memory: high-confidence entry)
- gdb-batch on the debug binary is the fast crash-symbolication path; thread names identify the pipeline (memory: high-confidence entry)
- The empirical sequence that worked: repro → gdb frames → instrumented hypothesis → discrimination fix as probe → crash-moves-into-new-code as proof-of-corruption → storage audit → invariant found in sibling code's own comments
