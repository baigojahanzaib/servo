# Native acceptance: completed-image cache accounting on teardown

## Confirmed source defect
In `components/net/image_cache.rs`, completed-load insertions add bytes to the process-wide atomic `GLOBAL_COMPLETED_LOADS_BYTES`; individual removals subtract them. Both `ImageCacheStore::clear` and `discard_completed_loads` reset the per-cache byte count to zero without subtracting that cache's contribution. The global counter can therefore grow even when cached entries have been destroyed. This causes false global-budget pressure, not proof of a resident-memory leak. Existing eviction can then waste network, decode CPU, and latency. The fix does not alter budget sizes, visibility protection, image resolution or rendering quality.

## Code gate
- `cargo test -p servo-net --test main image_cache_accounting::completed_load_accounting_tests` (the production helper is included in the integration target; the net library disables its unit-test target).
- Build release servoshell/Feather as documented by the checkout; run existing image-cache and SVG integration tests.
- The two new tests cover per-cache isolation, repeated clear idempotence, and 1,000 refill/reset iterations.

## Native test (baseline and PR, identical machines and workloads)
1. Start each release binary in a fresh profile. Record commit, OS, process topology, build flags and process memory (private working set and commit on Windows; PSS/private memory on Linux; physical footprint on macOS). Record GPU allocation separately.
2. Temporarily sample GLOBAL_COMPLETED_LOADS_BYTES, completed_loads_bytes, resident decoded bytes, image-cache hit/miss and upload counts on the native diagnostic build. The logical completed-cache total is not RSS, and should equal the sum of local contributions when sampled at quiescence.
3. Serve a page with distinct cacheable PNGs totalling 40-100 MiB decoded. Open, wait for load, close or navigate away; repeat 30 times. Separately exercise the existing hidden-tab completed-load discard path, then return to the tab. After teardown, the global counter must return to its pre-cycle value, except for still-live cache entries. Repeat with two independent live pipelines, clearing one without changing the other's contribution.
4. Compare network requests, decode work, visible images, return-to-tab latency, process memory, and CPU across runs. Record all outcomes, including null results. No claim of RAM savings based solely on correcting the logical counter.
5. Verify close/drop following discard does not subtract twice, fresh image loads still succeed, and no corrupted/blank imagery or crash appears under concurrent iframe and tab churn.
6. Run image-related WPT tests unchanged and keep raw reports.

## Evidence boundary
Source mutation and reset-site checks performed. Rust regression tests added but not executed in the authoring environment (no Rust toolchain). Native memory/performance benefit unmeasured. Do not change defaults or claim a benchmark win until verified.
