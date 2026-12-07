# Image geometry registry retirement — native acceptance

## Finding
Display-list construction stores image-key visibility/geometry records in the process-wide pixels::IMAGE_GEOMETRY map. Scroll-time re-upload and memory eviction consult this registry. In the reviewed layout implementation, LayoutThread::drop removed font resources but did not retire image geometry owned by the destroyed pipeline. Old records therefore have a retention path across navigation and tab/iframe churn, and scroll-time scans can pay for dead pipeline entries.

Retire records for the exact WebRender pipeline ID in LayoutThread::drop. Preserve all other pipelines, including live iframes, and keep the existing conservative treatment of missing geometry. This does not change live display-list registration, eviction thresholds, or the geometry of a hidden but still-live document. It also does not resolve stale records within a still-live pipeline, or the existing single-record approximation for repeated image copies.

## Acceptance
- Build baseline feather-engine and this PR using identical native toolchain, preferences, release profile, and shell revision.
- Run cargo test -p servo-pixels --lib image_geometry_retirement_tests. Two tests cover cross-pipeline isolation, idempotence, and 1,000 retirement cycles.
- On a disposable native diagnostic build, record total registry entries and entries by pipeline ID before and after pipeline destruction. Load a local page with 500 distinct images, navigate to a blank document, repeat 30 times. Independently create and remove same-origin iframes. Wait for actual layout teardown, not merely navigation initiation or BFCache suspension. Retired pipeline counts must reach zero; live pipeline counts and protection flags must remain intact.
- Keep two tabs and nested frames live while closing a third. Scroll the remaining image-heavy pages, switch tabs, revisit cached pages, resize and zoom. No visible black or missing images, unintended re-upload, or crash. Run a control with FEATHER_IMGMEM=0.
- Compare process-tree private/PSS memory, registry size, scroll CPU and p95 frame latency with baseline. The map may retain its allocation high-water capacity; removing records does not guarantee physical memory savings.
- Run the native image-cache and relevant layout/image WPT suites unchanged. No measured compatibility or RAM gain until raw evidence exists.

## Evidence boundary
Source inspection and two Rust tests authored. Native Rust compilation, test execution and memory/CPU measurements remain pending. No claims of eliminating a physical leak or of a measured performance improvement.
