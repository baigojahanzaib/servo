# Failed-image cache entry bound — native acceptance

Stacked on #1058 (and #1048). Failed network/decode results were stored in the completed image map and decoded-image LRU indefinitely when decoded-byte pressure was low; their image_bytes charge is zero, despite URL, origin and container metadata. Split failed entries into their own FIFO and keep at most 2,048 recent failures per pipeline. Successful images remain governed by the existing decoded-byte policy. Explicit removal and full/hidden completed-cache resets also retire FIFO entries. This is a count bound, not a byte bound on arbitrary-length URLs or a process-wide limit. The initial cap is a proposed policy.

## Native qualification

1. Build #1058 and this stacked head in identical native configurations. Run `cargo test -p servo-net --test main failed_image_cache_` and the full image-cache integration suite. The two tests exercise real cache methods, 2,049 failure completions, recent negative hits, successful-image preservation, explicit eviction and discard.
2. Serve a local fixture that produces 404/invalid images from thousands of distinct URLs, then replaces/removes them. Record map and FIFO lengths, decoded bytes, network requests, process-tree private memory and CPU. Check that the failed working set plateaus without disturbing successful image retention. Repeat with multiple frames and ordinary mixed-success pages.
3. Acceptance must include a page with more than 2,048 *simultaneously live* failing elements and repeated layout/paint, plus a rapid concurrent completion/listener registration stress fixture. Old failures may be retried after eviction; reject the policy if it causes a persistent retry loop, duplicated error/load events, or stranded late listeners. The cap is not a promise that older failures remain negatively cached.
4. Exercise network error then recovery, repeated use of a recent failed URL, explicit eviction, tab hide/show and reload; compare actual images, errors, and fetch counts to baseline. Run HTML image and relevant CSS-image WPTs unchanged.
5. Do not merge until native compilation, listener lifecycle and network churn are qualified. Measure actual benefit using a stable process-tree sampler; no RAM savings or WPT delta claimed. Reconsider cap or admission policy if normal workloads regress.

## Evidence
Source review and two native integration tests authored; no Rust execution or live browser measurement in this environment. Retarget after #1058 and its parent merge.
