# Audit increment 54 — CacheStorage persistence execution plan

## The gap

`MemCacheStorageEngine` (components/storage/cache_storage.rs) holds everything
in a HashMap — caches vanish on browser restart. Every real offline-first PWA
expects persistence: without it the entire install-time population cost is
repaid on every browser launch, and offline-first is meaningless across
restarts. With the capstone passing, this is now the largest real-world SW gap.

## Key infra discovery: the bottle system already exists

`open_cache` already calls `proxy_map.handle.create_database(bottle_id,
cache_name)` (client_storage.rs) — the same per-origin database registry the
new sqlite IndexedDB uses. It returns a **PathBuf: a dedicated per-cache
directory** under `bottles/<cluster>/<uuid>` inside the profile, created and
tracked by the SqliteEngine registry. The cache engine currently discards it.

## Implementation shape (est. half-day)

Skip sqlite for entries — entries are simple serde structs (url, status,
status_text, headers, body bytes; `CachedResponse` already derives
Serialize/Deserialize). Write-through file backing is sufficient and much
simpler than relational mapping:

1. MemCacheStorageEngine gains `dirs: HashMap<(origin, cache_name), PathBuf>`
   populated in open_cache from create_database's return (currently ignored),
   plus a `base_dir`-less memory mode for tests (existing `memory()`
   constructor path — keep purely in-memory there).
2. Write-through: put_entry/delete_entry serialize the cache's entry list
   (or per-entry files keyed by url-hash — better for large caches) into the
   bottle directory. bincode or serde-json; bincode for binary bodies.
3. Load: open_cache, when the directory already has content (create_database
   returns `(path, false)` for existing — the bool flags newly-created),
   deserializes entries into the in-memory list before answering. Lazy per-
   entry loading is a refinement; eager is fine at PWA cache sizes (~tens of MB).
4. Update-registration flow will need cache survival across worker versions —
   write-through already gives it.
5. Verify: capstone harness + restart — launch once (populate), kill, relaunch
   with the SAME config dirs (NOT fresh — first time the harness reuses them),
   navigate directly: NAV-MATCH-RESOLVED hit=yes with no install event firing
   proves persistence.

## Ordering note vs other gaps

Do this BEFORE update-registration flow: persistence without update flow is
still useful (same-version offline works); update flow without persistence
isn't (nothing survives to update).
