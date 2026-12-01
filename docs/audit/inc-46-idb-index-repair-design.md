# inc-46 — IDB index repair: implementation design (follows inc-44)

Resumption document for the IDB index repair arc. Everything needed to
implement without re-deriving the analysis. Verified against feather-engine
tip (post-#325/#327/#328).

## Existing assets (do NOT rebuild)

- `evaluate_key_path_on_value` / `extract_key` — components/script/dom/indexeddb/key.rs —
  full key-path extraction on JS values, already used for object-store inline keys.
- Schema already deployed (create.rs): `object_store_index(id, object_store_id,
  name, key_path, unique_index, multi_entry_index)` metadata table;
  `index_data(index_id, value, object_data_key, object_store_id)` and
  `unique_index_data(...)` entry tables — WITHOUT ROWID, correct FK shape,
  `unique_index_data` PK(index_id, value) gives spec ConstraintError semantics
  for free via sqlite uniqueness violation.
- sea_query builder pattern in the engine for range queries (`range_to_query`).
- `encoding::serialize`/`deserialize` for key blobs — **VERIFY FIRST**: whether
  byte ordering of serialized keys matches IDB key ordering (spec: number <
  string < date-ish ordering across types). If not order-preserving, range
  scans need in-memory sort or a different serialization for index keys.

## Implementation plan (in dependency order)

### Stage 1 — write-side maintenance
Frontend `IDBObjectStore::put` (idbobjectstore.rs:~371): after the value is
cloned (post Step 10), iterate the store's indexes and extract each index key
with `extract_key(cx, cloned_js_value.handle(), index_key_path, None)`:
- ExtractionResult::Key(k) → one entry; multiEntry indexes with array keys
  yield multiple entries (check extract_key multiEntry support — key.rs notes
  "multiEntry index keys unsupported" in Appendix A — if missing that's part
  of the arc, spec-wise arrays produce one entry per element).
- Invalid/Failure → no entry for that index (spec: record simply not indexed).
Plumb as new field on `AsyncReadWriteOperation::PutItem`:
`index_entries: Vec<(String /*index name*/, bool /*unique*/, Vec<IndexedDBKeyType>)>`.
Backend `put_item`: on insert, write rows to index_data/unique_index_data per
entry (serialize keys); unique violation → BackendError constraint → map to
ConstraintError DOMException. On overwrite of an existing primary key, DELETE
the old rows for (object_store_id, object_data_key) in both tables first.
`RemoveItem`/`Clear`: delete matching index rows (object_data_key for remove,
whole object_store_id for clear).

### Stage 2 — read paths
Extend `AsyncReadOnlyOperation` variants with `index: Option<String>` (or
index_id resolution at the engine). Engine query shape (per operation):
`SELECT od.key, od.data FROM index_data idx JOIN object_data od
ON od.object_store_id = idx.object_store_id AND od.key = idx.object_data_key
WHERE idx.index_id = <id> AND <range on idx.value> ORDER BY idx.value [LIMIT n]`.
Choose unique_index_data when the index is unique. key_range conversion
reuses `range_to_query` but target column is idx.value not od.key.
Map: get→first value, getKey→first object_data_key, getAll/getAllKeys→lists,
count→COUNT(*).

### Stage 3 — Iterate fix
`Iterate` must become index-aware: when the cursor source is an index, iterate
the join in index-key order honoring direction, and return
IndexedDBRecord{key: index_key, primary_key: object_data_key, value: data} —
currently key==primary_key always (wrong for index cursors). The frontend
cursor logic already consumes key/primary_key correctly.

### Stage 4 — WebIDL exposure
Uncomment get/getKey/getAll/getAllKeys/count in IDBIndex.webidl; implement in
idbindex.rs mirroring the object-store methods but passing index identity
through `execute_async` — which needs a source generalization
(currently `source: &IDBObjectStore`; make an enum or add optional index param).

### Stage 5 — verification
Extend the harness in work/idbtest (idb3.html pattern — independent per-feature
marks read back through devtools eval): index.get/getAll/count/openCursor
correctness incl. unique constraint violation, multiEntry arrays, range
queries, delete/clear maintenance, overwrite replacement.

## Traps noted during analysis
- The transaction model: reads must see writes in the SAME transaction (the
  engine executes operations serially on one connection per transaction —
  verify ordering is preserved through the async queue; existing object-store
  ops rely on this already).
- Indexes created in a versionchange upgrade on EXISTING data need backfill:
  create_index schema op must scan existing object_data rows and populate
  entries — frontend must extract keys from stored blobs... but stored values
  are postcard/structuredclone bytes — extraction must happen in the frontend
  where values deserialize. Design note: backfill is the hardest piece;
  consider staging it (indexes-on-new-writes first, backfill second) since
  most app usage creates indexes at db creation before writes.
- `value_locale` columns exist for locale-aware collation — ignore (spec
  optional, chrome barely uses).
