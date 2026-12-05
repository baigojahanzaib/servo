# Increment 398: CSS counter architecture assessment

Ordered-list markers currently render the first numeric marker as `0.` rather than `1.`. This is
not an accessibility-tree ordering bug: layout's `generate_counter_representation` explicitly
assumes a counter value of zero because Servo does not implement CSS counter state. The
`layout.css.counters.enabled` preference is false, and the HTML user-agent rule
`ol, ul, menu { counter-reset: list-item; }` is absent. Merely changing the constant or counting
only direct `<li>` siblings would be a per-case workaround: it would not implement nested counter
scope, `counter-reset`, `counter-set`, `counter-increment`, reversed counters, or the required
`counter-increment: list-item 0` override used by `<summary>`.

CSS counters are document-order state. An element inherits counter identity from its parent or
preceding sibling, but values from the immediately preceding element in tree order; resets create
self-nesting scopes whose visibility extends through following siblings within the originating
element's parent. Consequently, marker text cannot be derived from the list item or its ancestors
alone. Any correct implementation must evaluate preceding siblings and descendants of those
siblings, even when the rest of layout would otherwise rebuild only a dirty subtree.

A viable Servo design is a per-layout-pass counter resolver owned by `LayoutContext` behind
synchronized interior mutability. On first use it would walk the flat tree from the document root in
tree order, apply `counter-reset`, `counter-set`, `counter-increment`, and the implicit `list-item`
increment only to elements that generate boxes, and cache the resulting counter snapshot by opaque
node. Because `LayoutContext` is recreated for each reflow, the cache lifetime naturally matches the
style/DOM revision and remains correct even for partial box-tree rebuilds. The first use costs one
document traversal per reflow; that is simple and correct but needs measurement before enabling it
unconditionally. A later optimization can persist/invalidate scopes, but only after the semantic
model is correct.

The resolver must preserve nested scopes rather than use a flat name→value map. A practical model is
a vector of counter entries `(name, originating node, depth, value, reversed)` mutated during a
depth-first walk. Entries originating deeper than the current parent are discarded when unwinding;
entries inherited from ancestors remain mutable so increments inside descendants affect following
elements in the same scope. Reset replaces same-name counters originating on preceding siblings but
nests inside same-name counters originating on ancestors. Pseudo-elements also participate in
counter ordering, so full support must eventually model `::before`, `::marker`, and `::after` at
their tree-order positions rather than approximating them with the originating element.

Implementation prerequisites are therefore: enable the existing stylo counter properties, add the
HTML UA `list-item` reset rule, implement the scoped resolver and its cache, thread resolved values
into marker generation and `counter()`/`counters()` generated content, and implement counter-style
number formatting for nonzero values. HTML `ol start`/`li value` interaction must be verified against
the HTML rendering rules rather than hard-coded as sibling ordinals. Only after that mechanism exists
should decimal marker expectations change from `0.` to `1.` in accessibility and rendering tests.
