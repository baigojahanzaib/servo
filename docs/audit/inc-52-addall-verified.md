# Audit increment 52 — add/addAll implemented + worker-lifetime defect isolated

## VERIFIED: cache.addAll works

Install-event cache population via verbatim `cache.addAll(["/shell.html"])`:
`INSTALL-CACHE-POPULATED` confirmed. Implementation: per-input DOM-level
`Fetch()` (worker-originated, service-workers-mode none — no recursion),
write completion counted at the storage-acknowledgement level, first failure
rejects. cx threading required a Bindings.conf entry (`'cx': [..., 'Add',
'AddAll']`) — the codegen only passes cx to listed methods. Deviation
documented: no rollback of partial batches.

## VERIFIED: full lifecycle survives

Zero panics across install → activate → navigation. The first implementation
panicked the worker thread ("No pending promise for Cache PutEntryResult") —
addAll writes must register real pending promises because the storage thread
answers every write and handle_response asserts the queue invariant. Fixed by
completing off the write acknowledgement, which is also more correct.

## ISOLATED: worker reaped mid-chain during navigations — THE blocking SW defect

Instrumented chain: `NAV-FETCH-EVENT` fires (pre-chain beacon arrives), but
`caches.match()` inside the navigation respondWith chain NEVER resolves, and
the navigation completes anyway (shell executes). Subresource chains with the
identical storage roundtrip work fine (inc-49 cacheprobe). Reconstruction:
the in-flight fetch event does not pin the worker (lifetime semantics absent
— the inc-47 documented gap); the navigation commits, the controllee page
unloads, the worker is reaped before the storage roundtrip completes; the
dropped mediator channel triggers network fallback — the same crash-mask
pattern as inc-45, now hiding a lifetime defect instead of a panic.

**This is now the top SW-correctness defect**: every real offline-first PWA
does `caches.match` (or cache-first logic) inside navigation respondWith —
exactly the pattern that loses the worker. waitUntil/lifetime semantics are
no longer a spec-fidelity nicety but the load-bearing piece. Implementation
shape for the next session: count in-flight fetch events per worker in the
manager (increment at dispatch, decrement when the respondWith promise
settles — the consumption point already exists in
serviceworkerglobalscope.rs) and refuse teardown while non-zero; waitUntil
extends the same counter for install/activate events.
