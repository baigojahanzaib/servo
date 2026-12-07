# Compact fragment background storage — native acceptance

BoxFragment previously embedded a Vec-sized BackgroundMode payload even for ordinary fragments, where the state is Normal or None. Put extra background layers in a boxed SmallVec with two inline layers. The common fragment now carries a smaller enum; ordinary table cells can keep two layers in one allocation. Cells with more than two layers may spill and need a second allocation, so table-heavy benchmarks are required. No changes to drawing order, shared styles, positioning rectangles or background suppression.

## Native gates
- Build the exact baseline and this PR on the same native compiler and shell. Run `cargo test -p servo-layout --lib compact_fragment_background_tests -- --nocapture`. The tests report actual field/type sizes and exercise 1/2/4 layers, order, spilling and clearing. Search the complete checkout for all BackgroundMode::Extra construction and iteration sites, and compile every consumer.
- Run the new CSS table-layer reftest `css/CSS2/tables/feather-table-background-layer-order.html` with the matching reference on both baseline and candidate. Run existing CSS2 table backgrounds, CSS tables, border collapse, writing modes, background images and style mutation tests. Compare exact native results without expectation changes.
- Measure identical pages with 10k, 50k and 100k generated ordinary boxes, then mixed ordinary/table pages and a table-heavy workload with four background layers. Record actual BoxFragment sizes, fragment population by background mode, allocation count/bytes, process-tree private/PSS memory, reflow latency, paint CPU and frame p95, across five runs each. The reduction in sizeof(BackgroundMode) is not necessarily the reduction in sizeof(BoxFragment) or allocator size class. Reject material common-workload regressions.
- In visible Feather, scroll/resize/zoom tables; dynamically switch table backgrounds and remove rows/columns. Test spans, separate/collapsed borders, vertical writing modes and transparency. Confirm identical pixels and no stale styles. Compare in both single and multiprocess configurations.

## Evidence boundary
Source edits, two Rust regression tests and a static WPT reftest pair authored. Native build, test execution, screenshots and memory benefit not measured in this environment.
