# HTTP cache item estimate and ghost-history memory

## Source-confirmed finding

The in-memory HTTP cache uses Quick Cache 0.7.0. Its constructor takes two separate quantities: estimated resident **items** and weight capacity. The current code passes the byte budget to both parameters. At the default 64 MiB byte budget this requests an estimate of 67,108,864 items, even though every entry is charged at least 2,048 bytes. The conservative count estimate is 32,768, a 2,048-fold correction. Quick Cache uses this estimate to size the eviction-history (ghost) allowance and choose shard configuration; the default ghost fraction is 50%. This does **not** prove the full allowance is allocated at startup.

See the pinned dependency API: https://docs.rs/quick_cache/0.7.0/quick_cache/struct.OptionsBuilder.html and https://docs.rs/quick_cache/0.7.0/quick_cache/sync/struct.Cache.html.

The fix shares the existing minimum-entry weight constant and derives the item estimate from the configured byte budget. The actual weight capacity remains unchanged. This does not fix underestimated compressed bodies, accumulating same-URL variants, or other sources of RAM retention.

## Native acceptance

1. Build baseline and patched engine with identical release settings and shell. Run:
   `cargo test -p servo-net --test main http_cache_budget::tests`
   `cargo test -p servo-net --test main http_cache`
   Three new tests are included in the actual integration harness (net's library unit-test target is disabled).
2. Use the same cache byte budget and disposable profiles. Measure fresh browser startup and steady state. Run a local HTTP fixture that requests at least 100,000 distinct cacheable small resources over time with bounded concurrency and then revisits a hot working set; compare memory after multiple cache rotations. Test 64 MiB default and smaller configurable budgets separately.
3. Instrument Quick Cache metadata allocations/ghost counts if available in the native diagnostic build. Confirm reduced ghost allowance, stable cache weight, and no unacceptable cache-hit or throughput regression. Record process-tree memory (PSS/private bytes), CPU, network transfers and hit rate. Do not infer memory savings directly from the numerical item-count correction.
4. Run the existing HTTP cache and Fetch WPT groups, including revalidation, partial responses, reload, and simultaneous requests. Preserve native results. No disk-cache settings, browser defaults or WPT expectations changed.

## Evidence boundary

Source inspection and dependency API verification completed. Three Rust regression tests added. Rust compilation, native benchmarks and RAM impact are not verified in the authoring environment.
