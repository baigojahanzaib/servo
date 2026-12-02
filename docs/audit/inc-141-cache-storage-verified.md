# Audit increment 141 — Cache Storage API verified near-complete (Linux)

**Date**: 2026-12-02
**Method**: live probe in the feather shell (release build, Xvfb, localhost
serve, window-title extraction), extending the inc-140 service-worker
verification to the offline-readiness pair API.

## Result

Probe 1 (core roundtrip):
```
api:true | open-ok | put-ok | match:hit | body:CACHED-BODY | err:TypeError: caches.keys is not a function
```

Probe 2 (management surface):
```
has:function | delete:function | keys:undefined | match:function |
has:true | delete:true
```

Decoded:

| Capability | Verdict |
|---|---|
| `window.caches` present | PASS |
| `caches.open(name)` | PASS |
| `cache.put(url, response)` + `cache.match(url)` roundtrip, correct body bytes | **PASS** — the defining capability |
| `caches.has(name)` | PASS (returns true after population) |
| `caches.delete(name)` | PASS (returns true) |
| `caches.match(url)` cross-cache lookup | surface present (function) |
| `caches.keys()` | **MISSING — `undefined`** |

## Verdict

Cache Storage is **verified-near-complete**: everything an offline-first app
needs at runtime (open, put, match, has, delete) works with correct
roundtrip semantics. The single gap is `caches.keys()` — cache-name
enumeration — used mainly by cache-cleanup/migration logic (the standard
versioned-cache pattern `keys().then(deleteStale)`). That pattern will
throw on the first cleanup pass even though the caching itself works —
a silent-but-shallow breakage class worth closing.

**The gap is lane-scale-plausible**: `keys()` is pure enumeration over the
same backing store `open`/`has`/`delete` already manipulate — no new
machinery, just one more accessor wired through the same layers. Sized as
a standalone small fix; entry point: the `CacheStorage` webidl binding vs.
the storage backend's cache-name list.

Combined with inc-140 (SW fetch interception verified), the offline
readiness stack is now empirically grounded: interception works, storage
works. A minimal offline app (register SW, cache shell, serve from cache)
should function in feather today; cache-version-migration cleanup is the
one pattern that throws.

## Repro harness

`/tmp/swtest/cache.html` + `cache2.html` on the Linux lane VM — same
defensive step-reporting pattern as inc-140.
