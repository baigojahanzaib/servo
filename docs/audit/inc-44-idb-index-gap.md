# inc-44 — IndexedDB index support is effectively absent (windows lane, empirical + static)

## Verdict for the completeness audit

IndexedDB row updates from PARTIAL to **PARTIAL-with-critical-gap**: object
store operations work end-to-end, but **index support is non-functional** —
both the common read methods and the underlying query paths are absent.

## Evidence (empirical, live probe, windows release tip)

Controlled feature-matrix probe served locally, results read back through
devtools eval (harness: `work/idbprobe*.py` + `work/idbtest/idb*.html`):

- `indexedDB.open` / upgrade / createObjectStore / createIndex / put / get /
  transactions — all PASS. The base object-store surface works.
- `store.index("byName")` returns an object with correct `.name` — but
  **`idx.get` is not a function** (TypeError). Site code following the
  ubiquitous `store.index(x).get(key)` pattern throws and typically dies
  silently inside promise chains.

## Static confirmation (WebIDL ground truth)

`components/script_bindings/webidls/IDBIndex.webidl`: `get`, `getKey`,
`getAll`, `getAllKeys`, `getAllRecords`, `count` are all **commented out** —
only `openCursor`/`openKeyCursor` are exposed. `IDBObjectStore.webidl` is fully
surfaced by contrast.

## Deeper backend finding (worse than the missing methods)

In the sqlite engine (`components/storage/indexeddb/engines/sqlite.rs`):

1. `index_data` / `unique_index_data` tables are written on index creation and
   deleted on drop — but **no SELECT ever reads them**. They are write-only.
2. `AsyncReadOnlyOperation::Iterate` (the backend op behind
   `index.openCursor()`) is implemented as `get_all_records` **on the object
   store keyed by primary key** — index identity is not even plumbed into the
   operation. `IndexedDBRecord` is built with `key == primary_key`.
3. `execute_async` takes `source: &IDBObjectStore` only — there is no
   index-source plumbing anywhere in the request path.

Net: even the one exposed index method (`openCursor`) silently iterates the
wrong data (primary-key order, unfiltered by index key). IDB indexes in servo
are create-only stubs.

## Impact

P0-relevant for IDB-heavy applications (offline-first apps, google docs class,
many PWA shells): indexed queries either throw immediately (`.get`) or return
silently wrong results (`openCursor`). This plausibly sits behind real-site
breakage attributed generically to "IDB partial" — candidates for re-test after
repair.

## Repair scope (assessed, NOT lane-scale)

Genuine feature implementation, engine-core, multi-session:

1. Plumb index identity (store+index model) through `AsyncReadOnlyOperation`
   variants and `execute_async`.
2. Implement index-aware query paths in the sqlite engine: SELECT against
   `index_data`/`unique_index_data` joined back to `object_data` for values
   (respecting key serialization ordering, unique vs multi-entry, range
   semantics).
3. Fix `Iterate` to iterate the index in index-key order with correct
   primary-key back-references.
4. Uncomment and implement the WebIDL methods as thin wrappers once the
   backend speaks index.

Recommend scheduling as a dedicated engine arc rather than folding into lane
sweeps. Follow-up verification (same day, code read): `put_item` writes ONLY to
`object_data` — it never touches `index_data`/`unique_index_data` at all. The only
references to those tables in the engine are DELETE cleanup on store/index drop.
Confirmed: the index tables are pure schema decoration — entries are never
written, never read. The repair arc therefore starts from zero index state,
not from correcting existing maintenance.

## Harness notes (banked)

- devtools eval harness confounds solved this session: numeric argv parses as
  IPv4 (never pass bare numbers); session restore clobbers FEATHER_START_URL
  timing — drive navigation through eval (`location.href=`) and re-acquire the
  console actor after navigation; verify zero lingering feather processes
  before booting (stale instances hold the devtools port).
