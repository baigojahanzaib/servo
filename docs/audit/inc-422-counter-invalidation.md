# Increment 422: counter invalidation

CSS counters and generated quote depth are both flattened-tree document-order state. The quote
invalidation mechanism in increment 420 was therefore too narrow: inserting a list item or a
counter-incrementing element could leave following list markers or generated `counter()` text baked
into clean reused boxes. Before this change, dynamically inserting a first `<li>` into a two-item
ordered list produced no accessibility update at all while waiting for the renumbered `3.` marker.

Layout now applies the same conservative structural-damage invalidation when the document uses any
generated document-order state: generated quote items, generated `counter()`/`counters()` items,
explicit counter properties, or list items (which increment the implicit `list-item` counter). This
is broader than the quote-only rule because list items are common and their marker values are visible
document-order output.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_ordered_list_dynamic_insertion_counters`
- `test_accessibility_dynamic_generated_counter_invalidation`
- quote-depth and counter regression tests

Performance note: the mechanism is deliberately conservative and can rebuild more than strictly
necessary when structural damage occurs in a document using counters. Finer invalidation requires
persistent cross-layout document-order state snapshots or dependency tracking; that tradeoff is
preferable to stale visible numbering in the current correctness-focused implementation.
