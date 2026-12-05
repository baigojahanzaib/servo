# Increment 403: reversed counter initial values

## Finding

`reversed(name)` in `counter-reset` may omit its integer. CSS Lists requires the initial value to be
calculated at layout time from every increment or set applied to that same counter instance in the same
scope. This is necessarily non-local: a reversed counter on a list container depends on list items that
occur later in tree order, so a single forward counter simulation cannot know the initial value when it
first snapshots the counter.

Servo now uses a two-pass resolver. The first pass performs the existing scoped tree simulation while
assigning each instantiated counter a deterministic instance identity and recording ordered increment
and set operations for that instance. Dynamic reversed instances are provisionally initialized to zero.
Because counter operations and scopes do not depend on counter values, that first pass observes the same
operation sequence as the final layout. Afterward, each dynamic initial value is resolved with the CSS
Lists negated-increment algorithm, including the last-non-zero-increment correction and counter-set
boundary. The second pass replays the deterministic tree simulation with those initial values and is
the snapshot source consumed by markers and generated content. The cache remains scoped to one
`LayoutContext`/reflow, so no stale persistent state is involved.

This implements the HTML `<ol reversed>` case even though bare CSS `reversed()` interoperability is
still limited. With an explicit `start`, HTML supplies an adjusted integer and uses the explicit
reversed-counter path; without `start`, the dynamic algorithm supplies the initial value.

## Validation

`test_accessibility_reversed_ordered_list_html_values` passes on Linux: a three-item `<ol reversed>`
exposes markers `3.`, `2.`, and `1.` rather than the former `-1.`, `-2.`, `-3.` sequence. Explicit `reversed start=5` exposes `5.` then `4.`, and nested reversed lists independently expose `2/1` at each scope.

## Remaining limitations

- Counter instantiation as a side effect of `counter()`/`counters()` is still not modeled in the
  operation log.
- `::marker` and nested pseudo-element counter operations are still not simulated.
- Most non-decimal predefined counter-style systems still need value-dependent implementations.
