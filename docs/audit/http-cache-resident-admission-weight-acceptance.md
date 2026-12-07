# HTTP cache initial decoded-allocation accounting

Stacked on #1054. Compare against that branch first; its corrected item-count estimate remains unchanged.

## Mechanism

The old ByteWeighter freezes its first charge from wire Content-Length or a 256 KiB estimate, including when the actual decoded body is already complete. Disk-restored responses and fast completed responses can therefore be substantially undercharged (compressed bodies) or overcharged (short completed bodies). A multi-variant entry also charged metadata overhead only once.

Use the actual Vec allocation capacity for an already completed body, the larger of current capacity and estimated wire length for a receiving body, and the existing estimate for unknown/unavailable data. Charge overhead for each variant. Nonblocking header/body locks avoid waiting on their owners under the cache shard lock. Sums saturate rather than overflowing. No public cache policy, byte capacity, or disk format changes.

This is an **initial-admission correction**, not a comprehensive live memory cap. Ordinary completion and variant mutations still leave a frozen weight. Quick Cache 0.7.0 has an atomic entry/reweight API, but changing an already resident charge outside that API corrupts accounting; furthermore its reweight path alone does not immediately evict all overweight entries. A separate measured design is needed to reconcile completed live entries and enforce per-shard capacity safely without stranding waiters or resurrecting invalidated disk rows.

## Native acceptance

- Build #1054 and this head with the same release toolchain. Run cargo test -p servo-net --test main http_cache_budget::tests and cargo test -p servo-net --test main completed_http_admission_charges_decoded_allocation. Three new helper tests and one end-to-end cache-admission test are added, in addition to #1054's three tests. Run the full HTTP cache integration suite.
- Use a disposable local HTTP fixture with identity, gzip, Brotli and chunked bodies. Include highly compressible content and a varied working set. Run fresh loads, then restart and force disk-cache rehydration. Instrument initial frozen charges, actual decoded capacity, variant count and cache hit/miss statistics. Confirm already-completed admission matches allocation capacity rather than wire bytes.
- Verify unfinished resources are not incorrectly evicted, shared awaiting consumers still finish, 304/revalidation and Vary/Range behavior remain correct. Test completed responses larger than a shard budget and check disk reuse. Record any actual admission/eviction changes and impact on cache hit rates.
- Compare five runs per scenario for private resident/PSS memory, sampled peaks, CPU, navigation latency and network bytes. Distinguish initial admission from later live growth. No RAM gain is claimed until measured. Run relevant Fetch/HTTP-cache WPT unchanged.

## Evidence boundary

Source inspection and exact changes; four new Rust tests added but not compiled or executed in the authoring environment. Native validation and actual memory benefit pending. Dependency #1054 must merge first, then retarget and review this diff.
