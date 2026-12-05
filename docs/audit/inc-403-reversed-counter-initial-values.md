# Increment 403: reversed counter initial values design

## Finding

`reversed(name)` in `counter-reset` may omit its integer. CSS Lists requires the initial value to be
calculated at layout time from every increment or set applied to that same counter instance in the same
scope. This is necessarily non-local: a reversed counter on a list container depends on list items that
occur later in tree order, so the current single forward counter simulation cannot know the initial
value when it first snapshots the counter.

A correct implementation should use a two-pass resolver. The first pass can reuse the existing scoped
tree simulation while assigning each instantiated counter a stable instance identity and recording the
ordered increment/set operations applied to that instance. After the pass, resolve each dynamic reversed
counter's initial value with the CSS Lists algorithm, which accumulates negated increments until a
counter-set boundary and includes the last non-zero negated increment correction. The second pass then
replays the same deterministic tree simulation with those initial values substituted, producing the
snapshots consumed by markers and generated content. Because layout contexts are per-reflow, the extra
pass remains cached per layout revision rather than becoming persistent mutable state.

HTML depends on this mechanism even if browsers do not yet interoperably support bare CSS
`counter-reset: reversed(list-item)`: `<ol reversed>` without `start` maps to exactly that form. With
an explicit `start`, HTML instead supplies an adjusted integer and already works through the explicit
reversed-counter path.

## Remaining questions

- Confirm exact sign handling against browser counterexamples while implementing; the specification's
  negated-increment algorithm is easy to misread, and simple Chromium probes suggest incomplete support.
- Counter operations inside pseudo-elements belong to tree-order positions and must be included in the
  operation log, not only host elements.
- A counter instantiated as a side effect of `counter()`/`counters()` interacts with the same instance
  identity model and should be designed together where practical.
