# SVG rasterization job lifetime — native acceptance

## Finding and scope

The old rasterization worker recreated its cache entry with entry(...).or_default() on completion, even after a source was retired or the pipeline cleared. The key-assigning stage tracked eviction with image-ID/size tombstones, not the identity of the specific job. A canceled result could therefore consume a tombstone or conflict with a newer request. Temporary hidden-tab discard also dropped all rasterization task entries and listeners without clearing all in-flight markers: a decoded result awaiting its WebRender key could lose its listener and leave an unresolved marker.

The candidate gives each rasterization a monotonically increasing, per-cache ticket. Workers check it before starting and before publishing; queued key assignment checks it again. Retiring a source invalidates its jobs and drops queued decoded results immediately, rather than storing tombstones. A full clear invalidates all tickets without reusing their values, and rejects late key batches in PipelineClosed. Temporary discard reclaims completed surfaces but preserves surviving-source pending jobs and listeners. Requests rejected for invalid dimensions no longer create empty rasterization task entries.

The policy deliberately allows a surviving in-flight SVG request to complete while hidden; this is not a blanket background suspension or a hard SVG memory limit. An already running resvg call is not interrupted. Existing SVG source retirement, fallback, and resvg panic policy require their own qualification. No rendering resolution or image budget changes.

## Native code and visual gates

1. Build identical native baseline and this PR with the checkout's pinned compiler and matching shell. Run `cargo test -p servo-net --test main svg_job_lifetime_` and the entire image-cache integration suite. Three new tests hold the WebRender key request until hide, explicit retirement, or full clear, then exercise the real key-batch path. Verify surviving listeners complete, retired queued pixels are released, and late batches do not repopulate destroyed caches.
2. Add a diagnostic worker barrier immediately before publishing a rasterization and a separate barrier before starting it. Retire the source or clear the pipeline while blocked; release the barrier. Verify that stale workers cannot recreate the task or enqueue/upload pixels. Repeat with a newer ticket for the same key in a controlled internal test. Check successful and panic outcomes. Record raw ticket/task/queue counters. The asynchronous tests included in this PR do not exhaustively control every worker interleaving.
3. On visible Feather, load local pages with inline SVGs, externally sourced SVGs, canvas drawImage of SVGs, multiple sizes, and identical SVGs shared by elements. Rapidly mutate/remove SVGs, navigate, hide/show tabs and close while rasterization or key assignment is pending. Repeat 100 times. Verify no blank frames, stale icon, missing listener, stuck pending request or crash. Preserve cross-element fallback behavior.
4. Compare task/queue lengths, decoded bytes, peak and settled private/PSS memory, CPU and return-to-tab latency. Run at least five identical workloads on both builds; record actual process topology, browser commits, OS and flags. The working job identity and released queue are not proof of a physical RAM reduction.
5. Run native SVG/HTML image/canvas and relevant CSS layout WPT groups without expectation edits. Preserve raw reports. Validate with single-process and multiprocess modes; review overlapping #1048, #1058, #1059 and #1057 patches before constructing the combined candidate.

## Evidence boundary

Actual repository source edits and three Rust integration tests authored. Source anchors and references checked; the Rust compiler and native Feather executable are unavailable in the authoring environment, so compilation, tests, real rendering, WPT and RAM benefits remain pending. This is an independent draft against feather-engine, not dependent on the other unmerged image-cache PRs, but it overlaps their cleanup paths and requires integration review.
