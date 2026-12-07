# HTTP disk-write allocation concurrency — native acceptance

Stacked on #1053 (bounded disk-cache serialization). Compare against #1053, not the original unbounded serializer.

## Mechanism

Each HTTP write previously serialized a response to a separate buffer on an asynchronous network worker and then queued a SQLite blocking job. Multiple writes could retain encoded copies concurrently, even though the database mutex serializes the writes themselves.

Use one permit per disk-cache instance, acquired before scheduling a blocking job. Move serialization and SQLite work into that job, keep the permit until the actual worker exits (including cancellation of its awaiting task), and release the original cache-entry Arc after serialization. Oversize deletion uses the same metadata-aware routine as explicit deletion. No SQLite mutex is held while waiting for the resource lock.

The gate bounds overlapping HTTP write jobs and their serialization buffers, not the number of pending async callers or the total memory retained by their original response bodies. Code-cache writes and database reads are outside this gate. This is not a full cache-write ordering/invalidation fix. The single-permit setting is a proposed initial policy and must be evaluated against throughput.

## Qualification

- Build the exact baseline and stacked head, same toolchain, cache preferences and shell. Run cargo test -p servo-net --test main disk_cache_buffer::tests (four inherited bounded writer tests plus two new gate tests). Run the full HTTP cache integration suite.
- Run a local server providing 32 distinct cacheable resources, each 1–8 MiB, with deterministic content and validators. Test both simultaneous completion and staggered completion, then repeat with a deliberately slow disposable disk/profile. Use only local fixtures. Record actual configured cache size and ensure tested responses reach the disk store.
- Instrument active HTTP write jobs, pending callers, serialized output capacities, SQLite queue latency, and source-body ownership. Confirm active gated jobs never exceed one per disk cache, including cancellation. Measure peak PSS/private memory, navigation and download latency, CPU and cache persistence after restart. Compare five runs per profile, both warm and cold. Do not equate serialized-output capacity with total RSS.
- Verify cache content and validators are preserved, no deadlock between network/resource locks and SQLite, oversize stale rows are removed, concurrent same-URL responses/revalidation behave no worse than baseline, and clean shutdown completes. Exercise aborted navigations and cache clearing during pending writes. Existing invalidation ordering is not repaired by this PR; log any stale resurrection separately and do not accept a regression.
- Run fetch/HTTP cache WPT groups unchanged and keep raw reports. Reject if memory improvement comes at unacceptable throughput, cache-hit rate or shutdown regression.

## Evidence boundary

Source changes and two Rust concurrency tests added. Rust toolchain/native browser unavailable in authoring runtime; compilation, tests and actual savings pending. Do not merge before #1053; retarget and inspect diff after dependency merges.
