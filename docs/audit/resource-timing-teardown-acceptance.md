# Resource Timing permanent teardown: memory acceptance

This is a narrow cleanup patch stacked on engine PR #1051 (live resource observer delivery). The base for comparison is #1051, not the older implementation which incorrectly suppresses overflow observer delivery.

## Confirmed source behavior

The permanent Window pipeline teardown calls `clear_and_disable_performance_entry_buffer()` after cancelling future tasks. Previously, that function cleared the primary entries but did not release their backing vector allocation, empty the secondary overflow queue, reset the resource count/pending-full-event flag, or distinguish a live zero-sized buffer from a permanently disabled one. A late resource entry could therefore enqueue into a pipeline that could no longer drain its tasks.

The patch releases both timeline allocations and traced entry references, resets resource bookkeeping and rejects late resource entries after permanent teardown. It does not cap live Resource Timing storage, change observer delivery for live documents, clear observer-owned records, or change the BFCache policy. These separate retention paths require independent ownership evidence.

## Native qualification

1. Build #1051 and this stacked head with identical toolchain and preferences. Verify the engine build and tests.
2. Run `resource-timing/feather-observer-zero-buffer.html` and `resource-timing/feather-live-zero-buffer-resize.html` with the WPT runner, then full Resource Timing, Performance Timeline and User Timing suites. The second test is a control: live size zero can be reversed and must not activate permanent teardown logic. No expectation edits.
3. Run a local iframe-churn fixture: each same-origin child sets its resource buffer to zero and starts 16-32 local no-store fetches; remove/navigate the iframe while completions are arriving. Repeat 100 cycles. Also exercise completed bursts and a positive-size buffer. Use a bounded local server, not public websites.
4. On a local diagnostic build instrument primary/secondary entry count and capacity, resource count and pending-full flag directly before/after the teardown function, and late resource entry attempts. Require zero counts/capacity for the two released containers, false pending flag, and no repopulation after the permanent disable transition. If baseline never retains a secondary buffer at teardown, record that honestly instead of claiming a reproduced leak.
5. Verify normal iframe navigation, detached same-origin references, live zero-to-positive resizing, history navigation and BFCache restoration. The change must never run on a merely hidden or temporarily suspended document.
6. Measure stable full-process-tree memory and release latency before and after 100 churn cycles; compare like-for-like runs after GC/settling. A released buffer allocation is not a measured RSS improvement. Save raw logs and note any crashes, missing resource entries or unexpected timeouts.

## Evidence boundary

Source review and exact edits completed, new WPT fixture JavaScript syntax checked. No native Rust build, WPT execution, retained-memory measurements or proof that this is a dominant browser memory issue yet. Do not merge ahead of #1051; retarget to feather-engine and recheck the diff after that dependency merges.
