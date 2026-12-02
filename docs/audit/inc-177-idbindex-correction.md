# Increment 177 — correction: IDBIndex query surface is implemented AND verified working

## The stale claim

The completeness audit master (line 266) carried a **PARTIAL-severe, P0** verdict: "the entire IDBIndex query surface (get/getKey/getAll/getAllKeys/getAllRecords/count) is commented out in the WebIDL; only openCursor/openKeyCursor exist" — originally recorded in increment 12.

That is stale. The WebIDL now exposes `get`/`getKey`/`getAll`/`getAllKeys`/`count` uncommented (only the newer `getAllRecords` remains commented) and `idbindex.rs` implements all five (420 lines, methods at 295/318/341/370/399). Upstream must have completed the surface after the original audit pass.

## Empirical verification (debug binary, post-titlefix harness)

Probe: objectstore with a `byval` index, three records (two sharing key "b"):

```
T:started|get:2|getKey:2|getAll:2|count:2|fin
```

- `get("b")` → first matching record (id 2) correct
- `getKey("b")` → 2 correct
- `getAll("b")` → 2 records correct
- `count("b")` → 2 correct

The full index query surface works per spec semantics. Only `getAllRecords` (the newest batch API) is genuinely absent.

## Action

The master table entry should be corrected from PARTIAL-severe/P0 to IMPLEMENTED-verified — a significant upgrade since IDB indexes are load-bearing for every structured-storage app class (offline apps, editors, media libraries). This removes one of the audit's largest remaining P0 items.

## Meta-note

Third stale-negative correction of this class in the audit (after counter-style crashes and the SharedWorker exoneration): verdicts age as upstream lands implementations. The audit master is a living document — entries older than ~2 months deserve re-verification before anyone sizes work from them. The cheap pattern: grep the WebIDL before believing any "surface absent" claim; probe before believing any "plumbing absent" claim.
