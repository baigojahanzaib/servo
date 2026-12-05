# Increment 424: counter-property invalidation

## Finding

Counter values are document-order state, so a style-only counter mutation can invalidate clean
following siblings even when no element is inserted or removed. Before this change, mutating the
first item's `counter-increment` from `n 1` to `n 2` left the following generated counter values
stale: the accessibility tree never produced the expected renumbered `3` marker/text.

The document-order invalidation introduced for structural mutations now also treats any pending
restyle as potentially significant when the document uses generated counters or quote operations.
Pending restyles do not record which CSS property changed, and stylesheet/class mutations can alter
counter participation on descendants without making that relationship explicit at the pending-restyle
entry. Reconstructing generated content conservatively is therefore the correctness-preserving
mechanism.

## Validation

Linux validation with the HarfRust-only Servo test configuration:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_dynamic_counter_increment_invalidation` passes.
- `test_accessibility_ordered_list_dynamic_insertion_counters` passes.
- `test_accessibility_dynamic_generated_counter_invalidation` passes.
- `test_accessibility_dynamic_generated_quote_depth_invalidation` passes.
- `test_accessibility_generated_content_missing_counters_instantiate_zero` passes.

## Performance limitation

This is deliberately conservative: unrelated style mutations in a document using counters can now
force more generated-content reconstruction than necessary. A precise mechanism needs stable
cross-layout counter snapshots or dependency tracking. Raw `OpaqueNode` keys are not sufficient by
themselves for a persistent cache because removed nodes can be deallocated and addresses reused, so
that optimization needs a dedicated design rather than a local heuristic.
