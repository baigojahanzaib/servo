# Increment 407: counter-style invalidation

Custom `@counter-style` rules are unlike ordinary style rules: they do not participate in selector
matching, but they affect generated-content and list-marker text produced during box-tree
construction. A mutation, insertion, or removal of one of these rules can therefore leave every
element's computed style unchanged while still requiring pseudo-element boxes to be rebuilt.

Layout tracks whether counter-style rules existed before or after a stylesheet flush. When
stylesheet data changes in either state, it forces a root restyle and propagates box damage through
the document. The explicit root restyle is necessary because an otherwise-empty invalidation set can
leave every element clean; box damage is necessary because generated text is baked into cached
pseudo-element boxes rather than computed styles. Simply discarding the root box tree is insufficient:
constructors can reuse DOM-cached pseudo boxes unless those boxes are explicitly unset. This is
intentionally document-granular, but counter-style mutation is rare.

Validation:

- `cargo check -p servo --no-default-features --features harfrust`
- `test_accessibility_custom_counter_style_dynamic_update`

Remaining limitations:

- Counter-style lookup is document-global and does not implement shadow-tree scoping.
- Changes are invalidated at document granularity rather than only elements referencing the changed
  counter style.
