# Increment 401: CSS counter state and generated values

## Finding

CSS counters are document-order state, so their values cannot be derived locally from a list item or
generated pseudo-element. Servo now implements that state mechanism during layout: a per-layout-pass
resolver walks the flattened element tree once, applies `counter-reset`, `counter-increment`, and
`counter-set` in tree order, and caches counter snapshots for elements plus generated `::before` and
`::after` pseudo-elements. `LayoutContext` is recreated for each reflow, so the cache lifetime matches
the DOM/style revision and remains correct for partial box-tree rebuilds.

Counter instantiation follows the scoped self-nesting model in CSS Lists: reset instantiation replaces
same-named counters originating on the same element or its immediately preceding sibling, while counters
inherited from ancestors remain nested. Values still propagate through descendants of previous siblings
because the resolver evaluates the full flattened tree rather than counting direct siblings. Elements
that do not generate boxes cannot manipulate counters. Generated `::before` and `::after` content is
processed in tree order, which supports the common pattern of incrementing a counter in the same
pseudo-element whose `content` serializes it.

The implicit `list-item` counter is implemented as part of the same mechanism. The HTML user-agent
rules now reset `list-item` on `ol`, `ul`, and `menu`; list items increment it unless their own
`counter-increment` explicitly mentions `list-item`. Decimal, decimal-leading-zero, alphabetic, and
Roman counter styles now format values numerically, while the previous zero-only fallback remains for
predefined systems whose algorithms are not implemented yet.

## Validation

Linux validation with the HarfRust-only Servo test configuration:

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_accessibility_ordered_list_counter_values` passes, including nested ordered-list scoping.
- `test_accessibility_generated_content_counter_values` passes.
- `test_accessibility_generated_content_nested_counters` passes.
- `test_accessibility_generated_content_pseudo_counter_increment` passes.
- `test_accessibility_generated_content_counter_set_and_reset` passes against Chromium-observed
  increment-then-set ordering (`2`, `10`, `12` for the tested mutation sequence).
- `test_accessibility_list_marker_dynamic_style` passes with dynamic decimal markers now starting at
  `1. ` rather than the former hard-coded zero.

## Remaining limitations

- `reversed()` counters instantiated without an explicit initial value use zero. The required dynamic
  initial-value algorithm needs a separate lookahead/two-pass implementation.
- `counter()` and `counters()` do not instantiate a missing counter as a side effect; they serialize
  zero/empty output at the point of use. This is observable only in unusual counter-scope cases.
- Counter properties on `::marker` and nested pseudo-elements are not yet simulated.
- HTML `ol start`/`reversed` and `li value` attribute mapping is not implemented; these need proper
  presentational-hint/typed-`attr()` integration rather than a layout-local heuristic.
- Most non-decimal predefined counter-style systems still use their zero-value representation, and
  custom symbolic/numeric systems need value-dependent implementations.
