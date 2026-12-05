# Increment 402: HTML list counter attributes

## Finding

HTML maps list numbering attributes to counter presentational hints rather than direct ordinal
assignment. `ol start` adjusts the initial `list-item` reset, `li value` counter-sets `list-item` on
that item, and numbering resumes from the adjusted counter afterward. Because counter-set is processed
after increments, the implicit list-item increment must be applied before explicit `counter-set`
operations; otherwise every `li value` is off by one.

Servo now synthesizes the HTML presentational hints for valid integer `ol start` and `li value`
attributes, including dynamic invalidation when those attributes change. `ol reversed` is represented
using the CSS `reversed(list-item)` form; with an explicit `start`, its spec-adjusted numeric initial
value is used. Bare `reversed` still depends on the dynamic initial-value algorithm documented in
`inc-401-css-counters.md`.

## Validation

`test_accessibility_ordered_list_html_start_and_item_value` passes on Linux: `<ol start=5>` followed
by `<li value=9>` exposes markers `5.`, `9.`, and `10.`, matching the HTML presentational-hint model.
