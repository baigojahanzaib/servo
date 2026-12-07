# Polygon/path clip mask ownership and native acceptance

## Source-confirmed defect

Layout rasterizes a polygon/path clip into RGBA data up to 4096x4096 and calls upload_clip_mask_image. That path obtains a fresh WebRender image key and uploads the pixels immediately. There is no corresponding mask ownership record in the display list or its teardown path. A full-size mask can have 64 MiB of raw pixels; this is an allocation-size calculation, not an observed GPU allocation or leak. Rebuilding the same shape may generate many unique keys. Paint's display-list rate limiter can abandon intermediate lists after their masks were uploaded, so immediate deletion on layout replacement is not a safe fix.

## Change

- Carry exclusive mask pixels in the serialized display-list payload. No WebRender image is registered until that list is actually submitted. The masks remain byte-identical RGBA coverage at the same dimensions.
- Track submitted mask keys per Paint pipeline. Add new masks and retire previous keys in the same transaction as the replacing display list, consistent with WebRender's transaction/resource lifetime contract (https://doc.servo.org/webrender/render_api/struct.Transaction.html). Deferred/superseded lists own only CPU/shared-memory payloads; dropping them cannot orphan an already uploaded key.
- Empty lists, pipeline exit (both exit sources) and WebView removal retire the submitted keys. Do not delete unrelated DOM images, video, canvas or other pipeline masks.
- The old upload_clip_mask_image trait method remains in the tree for now; the polygon/path display-list path no longer calls it. Audit other call sites in the native full checkout.
- This does not deduplicate immutable masks, limit per-list mask dimensions further, change rasterization algorithm, or bound all producer/IPC/in-flight payload memory. Transient overlapping transactions and renderer residency still require measurement.

## Native acceptance

1. Build baseline feather-engine and this PR with identical shell, compiler, release configuration and prefs. Compile all workspace crates using the changed paint API and verify IPC payload compatibility within a matched build. Run `cargo test -p servo-paint --lib clip_mask_lifetime_tests` (two new transaction-state tests). Test normal/direct, off-thread paint and multiprocess modes; do not merge if any call site or serialization fails.
2. Run the new reftest in both worktrees (copy test and reference to baseline):
   `python3 tests/wpt/tests/wpt run --yes --headless --processes=1 --binary /absolute/path/to/servoshell --log-wptreport /absolute/path/to/report.json servo css/css-masking/clip-path/feather-polygon-mask-lifetime.html`
   The final state must show the half-width green rectangle and full-width second rectangle, even after rapid mutations. This is a rendering control, not proof of memory improvement. Run the existing CSS masking/clip-path and transforms suites, including polygon/path and fill-rule tests.
3. In visible Feather, serve local fixtures with static and animated polygon/path clips. Rebuild for 100, 1,000 and 10,000 frames; exercise a burst shorter than the display-list rate-limit interval, final update after deferral, mask removal, hide/show, zoom, scroll, iframe destruction, navigation and tab close. Verify screenshots and video, no missing masks/blank frames, no WebRender unknown-key errors, no hangs or crashes.
4. Add local diagnostics for created mask keys, submitted/retired keys, deferred payload count/bytes, WebRender live resource counts, IPC backlog and process-tree memory. Test large masks (one 4096x4096 RGBA mask has 64 MiB of payload) and hundreds of small masks on a page. Shared-memory handle/IPC limits and renderer transaction ordering are explicit acceptance gates; no assumption that all payloads fit transport.
5. Compare same hardware and same workload, both single and multiprocess, with default rate limiter and an explicit no-rate-limit control. Capture peak sampled memory, GPU allocation separately, settled memory after replacement/close, CPU and frame p95. The logical submitted-key set should equal the latest submitted list per live pipeline; older submitted keys must be retired, and discarded deferred masks must never be registered. Confirm resources actually drop when the scene is replaced/destroyed before claiming RAM savings.
6. Integration with #1057 (layout teardown) and concurrent paint changes needs a clean combined build and independent review. No WPT expectation changes, no rendering-quality trade-off, no score change claimed.

## Evidence boundary

Source review and exact edits completed across layout, shared Paint transport, pipeline state and renderer. Two Rust transaction-state tests and a dynamic WPT reftest added; JavaScript syntax checked only. Native Rust build, WebRender execution, screenshots and physical memory benefit are not verified here. This is an architectural draft requiring native validation before merge.
