# Increment 427: generated-content alternative-text counter architecture

## Finding

CSS generated content alternative text is the `<content-list>` after `/` in the `content` property.
That grammar permits `counter()` and `counters()` as well as strings and `attr()`. Servo currently
resolves strings and basic attribute substitutions in accessibility alternative text, but silently
omits counter items.

This cannot be fixed inside accessibility serialization alone. Visual counter resolution happens
during box construction because it needs `LayoutContext` for document-order counter state and custom
`@counter-style` lookup. `AccessibilityContext` runs after layout and intentionally has only the
`LayoutThread`, stacking-context tree, focus, and damage information; it has no `LayoutContext`,
style context, or counter-state cache. Recomputing counter state there would duplicate layout's
flattened-tree simulation and still could not resolve custom counter styles.

## Required mechanism

Resolve alternative text while `generate_pseudo_element_content` still has `LayoutContext`, using
the same document-order counter snapshot as visual generated content. Store the resulting immutable
alternative-text string with the generated pseudo-element box or transfer it through a per-reflow
side table that is persisted with the layout result. Accessibility serialization must consume that
pre-resolved string rather than reparsing `content` items itself.

Important constraints:

- Do not use persistent raw `OpaqueNode` caches without lifetime-aware invalidation; inc-424 already
  documents why removed-node address reuse makes naive persistent snapshots unsafe.
- The side table/box payload must be replaced whenever generated document-order invalidation forces
  box reconstruction. It must not survive independently across reflows.
- `counter-reset`, `counter-increment`, and `counter-set` remain inert in alternative text itself;
  only counter uses are resolved.
- Quote operations in alternative text need a separate standards pass before implementation. The
  visual quote-depth simulation intentionally processes rendered content before the slash; whether
  alternative-only quote operations select or mutate depth is not established here.
- Typed `attr()` is outside this increment; the current parser/data model exposes only the basic
  name plus fallback form used by existing generated-content support.

## Validation state

Architectural audit only. No runtime behavior changed in this document increment.
