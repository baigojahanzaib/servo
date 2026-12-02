# Audit increment 78 — IndexedDB conformance verified: 27/27 at Chrome parity + cross-restart durability

Linux lane, 2026-12-02. Closes master-list item #2 (P0 "IndexedDB completeness verification") — the last unverified P0/P1 storage item.

## Method

Comprehensive operation-level probe (`idbtest.html`, banked in `docs/audit/perf-harness/`): object stores (keyPath / autoIncrement / out-of-line keys), indexes (plain + **multiEntry**), put/get/getAll/getAllKeys/count, key ranges (bound/lower/upper-open), cursors (forward order, reverse order, cursor-update), delete, **transaction abort rollback**, close/reopen persistence, **versionchange upgrade**. Chrome headless run first as the reference oracle — 27/27 PASS. Then feather release binary against the identical page.

## Results

**feather: 27/27 PASS — operation-for-operation identical to Chrome.** Notably:

- **multiEntry indexes fully work**: `get`/`count` per element, cursor iteration over multi-entry values correct (`1,2` for tag "b" spanning two records) — the audit's stale "multiEntry unsupported" verdict is now empirically dead, not just source-refuted (see also servo#445).
- **abort rollback correct**: aborted transaction's put invisible afterward.
- **cursor direction order correct** both ways.
- **out-of-line keys** (string AND numeric) work.
- **versionchange upgrade** path works (v1→v2 schema mutation).

## Cross-restart durability — VERIFIED

Separate probe (`idbverify.html`): killed the browser (kill -9, not clean shutdown), restarted, opened the database with no upgrade callback. `PASS db-survived-restart` (no upgradeneeded fired — database was NOT recreated), `PASS data-survived` (cursor-updated value ALPHA2 intact), auto-increment rows intact, v2 schema intact. The sqlite backend (`components/storage/indexeddb/engines/sqlite`) delivers real durability, including across an unclean kill — the corruption-resistance question is answered by construction (sqlite transactional writes) plus this empirical evidence.

## Verdict correction

Master table §1 IndexedDB row: **PARTIAL → IMPLEMENTED** (operation-level conformance at Chrome parity; durability verified). The "next class of site breakage after media" worry is retired: heavy-IDB apps (notion-class) have no operation-level excuse to break — remaining risk narrows to scale/performance behavior under very large datasets, which is a performance question, not correctness.

## Harness notes

- The probe pages beacon to `/swlog` AND render into `<pre id=out>`.
- Headless-chrome gotcha: `--virtual-time-budget` does NOT advance IndexedDB (real async IO) — the dump-dom scraping path stalls at "running". The reliable pattern is headless chrome WITHOUT dump-dom, let the fetch beacon fire, read the server log. Feather beacons identically with zero accommodation.
- Classic IDB footgun hit during harness development: awaiting between requests on one transaction auto-commits it — per-step fresh transactions are mandatory in async/await probe style. (Harness bug, not a browser difference — chrome reference confirmed.)
