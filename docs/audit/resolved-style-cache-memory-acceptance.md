# Resolved-style cache memory budget — native acceptance

## Mechanism and scope

The Window getComputedStyle memo cache previously limited the number of entries to 8,192, without limiting the size of serialized answers. Long CSS values such as data URLs and serialized lists can therefore consume much more memory than the entry count implies. This patch preserves the count limit, adds a 1 MiB aggregate UTF-8 string-length budget per Window, and bypasses memoization for individual answers larger than 4 KiB. Overwrites subtract the old value; overflow uses the existing clear-and-refill policy. Returned CSSOM values are never truncated. The existing layout-epoch, animation-timeline and pending-invalidation checks remain.

The new budget is a bound on cached string payload length, not total map allocation, process RSS or the transient allocation of a CSSOM query result. Actual benefit is unmeasured.

## Code gate

- Build the exact PR with the checkout's pinned Rust toolchain.
- Run `cargo test -p servo-script --lib resolved_style_cache_memory_tests`. Four added tests cover oversized answer bypass, replacement byte accounting including UTF-8, aggregate overflow and the unchanged entry count cap.
- Run CSSOM/computed-style, CSS values and relevant animation WPTs against the same baseline and PR native release binaries, corpus and preferences. Preserve the raw reports; do not change expectations.

## Native memory and throughput gate

1. Build baseline and PR with the same Feather shell and release configuration. Record commits, OS, hardware, process topology and binary SHA-256.
2. Use a local fixture with thousands of styled elements. Generate distinct valid long serialized CSS values (including background-image data URLs and large box-shadow lists), and repeatedly query them. Compare exact returned values against the baseline. Temporarily log memo entry count, payload byte counter and hit/miss counters. The patched memo must never exceed 1 MiB payload or 8,192 entries; a value over 4 KiB must not be retained.
3. Exercise repeated small queries and large-value queries separately, then a mixed workload. Measure p50/p95 query latency, CPU and process private/physical memory for at least five runs. Avoid attributing all fixture allocation to the memo: the DOM, CSS, JS and decoded images have independent ownership.
4. Mutate CSS, resize the viewport, animate transforms, navigate, close the tab and repeat. Verify correct computed style and compare memory after settling. Test detached nodes and multiple iframes. Inspect real workloads such as YouTube and GitHub for hit-rate or latency regressions.
5. Accept only with a passing build, native regression tests and no material real-site performance or correctness regression. Do not publish a RAM or WPT gain without measured evidence. The numeric cap is a proposed initial engineering policy; revise it if measurements justify doing so.

## Evidence boundary

Source inspection, exact source edits and four Rust regression tests added. Native Rust toolchain and Feather executable unavailable in the authoring sandbox; the tests have not been executed there. No native build, WPT or RAM benefit claimed.
