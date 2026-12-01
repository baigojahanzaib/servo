# Audit increment 49 — CacheStorage verified working inside service workers

## Verified (live worker, absolute-URL harness)

`caches.open()` → `cache.put(url, new Response(...))` → `cache.match(url)` →
`.text()` roundtrip inside an activated service worker: beacon
`CACHE-MATCH [CACHED-CONTENT-123]` — exact content recovered. Zero panics.

Combined with the interception arc (#310-#338), the core offline-first PWA
stack is now functional end-to-end: registration → install/activate → fetch
interception with real method/headers/mode/destination/body → respondWith
synthetic or passthrough → CacheStorage persistence. The dominant real-world
SW caching patterns (cache-first, network-first, app-shell) are all
expressible.

## Fidelity gap — FIXED in the accompanying commit

`cache.put("/relative-url", ...)` threw `TypeError: Invalid URL` pre-fix —
spec says relative URLs resolve against the relevant realm's API base URL.
Fixed by resolving string inputs through `global.api_base_url().join(...)` in
`Cache::request_key` (covers put/match/delete) and `Cache::keys`. Verified:
relative put+match roundtrips exact content (`CACHE-MATCH [CACHED-CONTENT-123]`
with `/cacheprobe-resource` keys) where the pre-fix build rejected.
