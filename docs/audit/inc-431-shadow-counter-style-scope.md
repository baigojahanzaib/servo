# Shadow-scoped counter-style lookup

## Evidence

CSS Counter Styles defines `<counter-style-name>` as a tree-scoped name and says uses in `list-style-type`, `counter()`, and `counters()` are tree-scoped references. CSS Shadow therefore requires lookup to start in the referencing tree, then walk through containing shadow roots toward host trees and finally the document tree.

Chromium accessibility-tree probes of generated content showed the expected global-name behavior:

- a document `@counter-style x` with no shadow-local override was usable inside a shadow tree (`b` for value 2);
- a shadow-local `@counter-style x` overrode the same-named document rule (`10` for value 2).

Servo previously ignored tree boundaries: custom counter-style lookup scanned every origin's document-level extra data and used the first same-named rule regardless of where the counter was generated.

## Mechanism

`Stylist::lookup_counter_style` now performs the shadow-tree search for a layout element. It walks the element's containing shadow root, then each host's containing shadow root, before falling back to document-level cascade data. Shadow-root cascade data is author data, so shadow rules are read with the author guard.

Layout threads the originating `ServoLayoutNode` through generated-content, list-marker, fallback, and `system: extends` counter resolution. This keeps nested counter-style references in the same tree scope as the original use instead of reverting to global lookup.

## Validation

`test_accessibility_shadow_counter_style_tree_scope` constructs:

- a document alphabetic `x` used by normal document content;
- a shadow tree with no local `x`, which falls back to the document rule;
- a shadow tree with a local numeric `x`, which overrides the document rule.

The exposed generated values are `b, b, 10`. The focused test passes on Linux, as do generated-content custom counter styles, custom list markers, dynamic custom counter-style updates, and generated-content alternative-text counter regressions.

## Remaining architectural limitation

This is element-tree lookup, not the full CSS Shadow model of serialized tree-scoped references. Strictly, a counter-style reference captures the root of the stylesheet that declared the property or descriptor and retains that root across inheritance and shadow-boundary selectors such as `::slotted()`. Servo's `CounterStyle` computed values currently store only the identifier, not the cascade scope. Stylo already has `TreeScoped<T>`/`CascadeLevel` machinery for anchor and timeline names; counter-style values need an equivalent computed representation before inherited or slotted edge cases can be exact. The implemented mechanism covers the primary encapsulation case: rules and generated content in the same shadow tree, including fallback to outer trees.
