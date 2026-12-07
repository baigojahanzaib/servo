# Disk-cache serialization memory and accounting — native acceptance

## Confirmed findings

The HTTP disk cache previously constructed a full temporary Postcard blob and only then rejected entries larger than one quarter of the disk-cache budget. Oversized responses therefore could incur a large extra allocation merely to be discarded. Its oversize branch also executed SQLite synchronously and deleted the row without removing the corresponding LRU metadata or decrementing the tracked total.

This patch keeps the existing on-disk format and admission threshold. The bounded Postcard writer aborts serialization when the encoded output would cross the threshold, requests buffer growth no larger than the threshold, and distinguishes oversize rejection from other serialization errors. The actual allocator may round up allocations, and response bodies themselves are not bounded by this change. Oversized replacements use the existing blocking-worker delete path, which now only removes metadata after a successful SQLite deletion.

## Acceptance

1. Build baseline and candidate release with identical toolchain, cache prefs, platform and Feather shell. Run:
   `cargo test -p servo-net --test main disk_cache_buffer::tests`
   `cargo test -p servo-net --test main http_cache`
   The first command targets the four new tests in the actual production helper (the net library disables its standalone unit-test harness). Record existing baseline failures separately.
2. Use a disposable profile and local HTTP server. Set an isolated disk-cache database and a small disk budget, such as 16 MiB, and keep identical memory-cache settings. Serve cacheable responses that serialize below, exactly at (when constructible), and above the 4 MiB single-entry limit; also serve compressed and chunked variants. Trigger disk write-through/eviction and clean exit.
3. Verify admitted payloads round-trip byte-for-byte and are readable after restart, with headers/validators unchanged. Verify oversized values are not stored. First store a small version of one URL, then a larger cacheable response at the same URL that reaches the store path but exceeds the disk admission ceiling. Verify the stale row is gone and the in-memory LRU total matches the stored rows, before another eviction. Include unrelated cached entries to prove their metadata survives. Repeat 50 times. If a response never reaches the store path, log it as an invalid test, not a pass.
4. Instrument serialized buffer length/capacity and the disk-cache total in a diagnostic build. Record process-tree PSS/private memory and transient peaks during disk writes. Confirm oversize rejection does not construct a full encoded copy, and the Tokio network worker is not directly blocked by the oversize SQLite delete. Compare normal response cache-hit rate, serialization time, navigation latency, and network bytes against baseline.
5. Run HTTP-cache WPT, fetch, cache revalidation and range-response cases. Do not claim physical RAM savings or a compatibility gain without measured evidence. This does not solve undercharging of compressed/chunked bodies in the RAM cache, queued concurrent disk writes, or cache-write ordering races.

## Evidence boundary

Source inspection, verified dependency API (Postcard 1.1.3, use-std), exact changes and four Rust regression tests added. No Rust toolchain or native Feather build in the authoring environment; Rust tests and measured RAM savings remain pending.
