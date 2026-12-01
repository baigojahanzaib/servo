# Audit increment 53 — APP-SHELL CAPSTONE PASSED END-TO-END

## The defining offline-first PWA pattern, verified live (zero panics)

```
appshell-loaded          page registers the worker
INSTALL-CACHE-POPULATED  install event: cache.addAll(["/shell.html"]) populates
sw-active-navigating     activation observed; real navigation initiated
NAV-FETCH-EVENT          navigation intercepted (mode === 'navigate')
NAV-MATCH-RESOLVED hit=yes   caches.match found the shell in the cache
SHELL-HTML-EXECUTED      shell served from cache and executed
```

Every piece is stock PWA recipe code — no shims, no simplifications: install
handler with waitUntil+addAll, fetch handler with navigate-mode
discrimination and cache-first fallback. This is the architecture of
twitter/pinterest-class shells and every offline-first PWA.

## Correction to inc-52's lifetime theory

The "worker reaped mid-chain" reconstruction was WRONG. The actual defect was
much simpler: `caches.match` (CacheStorage-level) didn't exist — the call
threw synchronously during respondWith chain construction, before any
asynchronous work began. With the real implementation the chain resolves
fine. Lesson banked: synchronous throws inside event listeners produce the
same signature (chain never starts, fallback fires) as asynchronous lifetime
defects — discriminate by testing the chain primitives in isolation FIRST
(the cacheprobe subresource test already proved storage roundtrips resolve,
which was inconsistent with the lifetime theory all along).

## What this session's arc delivered (all merged or in-flight)

The SW capability matrix is now substantively complete for offline-first PWAs:
registration, install/activate events, skipWaiting, fetch interception with
spec-real request data (method/headers/mode/destination/body), respondWith
synthetic + passthrough + promise-wrapped, byte-fidelity, CacheStorage
put/match/delete/keys with relative keys, add/addAll, caches.match cross-cache.

## Remaining documented gaps (re-prioritized)

1. Update-registration flow (controllee tracking) — real apps version-bump workers.
2. waitUntil lifetime semantics — matters for slow cache population in install
   (our test populates one small file fast; large asset lists may race).
3. CacheStorage persistence — the engine is in-memory; caches don't survive
   browser restarts. Real PWAs expect persistence. Probably the largest
   real-world gap now: sqlite backing like the IDB implementation.
4. clients API (cross-thread enumeration).
