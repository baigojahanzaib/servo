# inc-49 — IDB index repair implemented and verified end-to-end

Follows inc-44 (gap analysis) and inc-46 (implementation design). Implementation
merged in #335, windows link repair in #344.

## Verification evidence

**Backend unit tests** (`cargo test --release -p servo-storage`): 16/16 pass,
including the new `test_index_maintenance` suite — entry writes, overwrite purge,
unique-violation error, multiEntry dedupe, delete/clear purge.

**End-to-end in feather (windows release build)**: 12/12 assertions PASS on a
real indexedDB database with three indexes (plain, unique, multiEntry):

```
get_hit PASS        get_miss PASS       getkey PASS         count_range PASS
getall_order PASS   getallkeys PASS     multientry PASS     unique_violation SEEN
unique_read PASS    overwrite PASS      delete_maint PASS   cursor_index PASS
```

Notable: `getall_order` confirms index-key iteration order (ages 25,30,35 →
bob,alice,carol), `getallkeys` confirms primary keys arrive in index-key order
([2,1,3]), `cursor_index` confirms cursor iteration reports key = index key and
primaryKey = object-store key with correct ordering, `overwrite`/`delete_maint`
confirm maintenance purges stale entries.

## Symptom-index entries

- **symptom**: windows link fails `LNK2019 unresolved external` for a
  hardcoded FFI `link_name` that works on linux → suspect: itanium vs MSVC
  mangling. Extract the real symbol from the generated `jsapi.rs` or the
  binary; never assume mangling portability. (fixed in #344)
- **symptom**: `index.get()`/`openCursor` on an IndexedDB index returns
  wrong/no data or iterates in primary-key order → suspect: pre-#335 builds;
  indexes were write-never/read-never. Fixed.
- **symptom**: trait implementation parameter-count mismatch on a freshly
  uncommented WebIDL method ("method has N parameters but declaration has
  N-1") → suspect: missing entry in the interface's `'cx'` list in
  `components/script_bindings/codegen/Bindings.conf`.
- **negative**: multiEntry key conversion is no longer `unimplemented!()` —
  array-valued index keys extract per-element post-#335.

## Residual deferrals (honest list)

- Unique violations surface as a generic backend error, not spec `ConstraintError`.
- Indexes created in a versionchange upgrade on pre-existing data are NOT
  backfilled — entries appear for new writes only. Apps that add indexes to
  existing stores in a migration will see empty indexes until rewrite.
  This is the highest-value follow-up.
- `getAllRecords` still unimplemented (needs IDBGetAllOptions plumbing).
- Reverse-direction cursor ordering unexamined.
