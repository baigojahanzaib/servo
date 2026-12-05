# Increment 420: generated quote invalidation

Generated quote depth is flattened-tree document-order state. A structural DOM mutation can change
that state in following siblings without changing their computed styles or dirtying them directly.
Because generated quote text is baked into pseudo-element layout boxes, the normal local invalidation
path reused those clean boxes and left stale quote text. A regression probe showed an inserted
unclosed opener producing `« « »` instead of the correct `« ‹ ›`.

Layout now detects pending structural restyle damage before snapshots are applied. If the document
currently uses generated quote items, layout conservatively starts restyle/damage propagation at the
document element, requests subtree restyle, and passes full box damage into box-tree reconstruction.
This mirrors the custom counter-style invalidation mechanism: reconstructed pseudo-element boxes
cannot reuse stale generated text merely because their elements were otherwise clean.

This is deliberately conservative. It only activates when structural damage is pending in a document
that already uses generated quote operations, but it can rebuild more of the document than strictly
necessary. That is preferable to incorrect quote output; finer dependency tracking would require
persistent cross-layout generated-state snapshots and per-pseudo invalidation.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_dynamic_generated_quote_depth_invalidation`
- `test_accessibility_nested_generated_quote_depth`
- `test_accessibility_unclosed_generated_quote_depth_across_siblings`
- `test_accessibility_generated_content_counter_values`

Remaining limitations:

- Counter values have the same document-order stale-box hazard, but are not covered by this
  quote-specific activation rule. Generalizing it needs care because implicit list-item counters are
  common enough that conservative full invalidation could be a performance regression.
- Quote items in `::marker` and nested pseudo-elements remain outside the quote-depth simulation.
