# Generated-content alternative text with `display: contents`

## Current limitation

Generated-content alternative text is resolved during box construction because counter resolution requires layout-time document-order state and tree-scoped counter-style lookup. The resolved string is stored on the pseudo-element's `LayoutBoxBase`; accessibility consumes that immutable result instead of reparsing `content` after layout.

A pseudo-element with `display: contents` does not generate a principal box. Its generated text fragments can exist, but `LayoutBox::DisplayContents` has no `LayoutBoxBase` and `with_layout_box_base` returns `None`. Consequently the layout-time alternative-text payload has no storage location for that pseudo-element, even though the visual generated content can still appear in the fragment tree.

## Why simple fixes are unsafe

- Reparsing counters in accessibility is impossible: `AccessibilityContext` lacks `LayoutContext`, document-order counter state, and custom counter-style lookup.
- Storing one optional string on the originating element is insufficient because `::before`, `::after`, and `::marker` can coexist and because the originating element itself may also be `display: contents`.
- A persistent raw `OpaqueNode` side table is unsafe without lifetime-aware invalidation; DOM nodes can be destroyed or reused while accessibility trees survive incremental updates.
- Attaching metadata to the first generated fragment is not currently possible without changing fragment identity/update semantics: fragments are immutable shared layout artifacts and may be split, merged, or reconstructed independently of the conceptual pseudo-element.

## Required architecture

Use a layout-produced, lifetime-scoped side channel keyed by stable pseudo-element identity. The map should be rebuilt or invalidated with the box tree and should associate `(originating opaque node, pseudo element)` with the resolved alternative text. Accessibility may read it only for the same layout generation used to produce its fragment geometry; stale entries must not survive DOM destruction or pseudo-element removal.

The storage should cover all generated pseudo-elements uniformly, including ordinary boxed pseudo-elements. Once that exists, the current `LayoutBoxBase` fast path can either be retired or retained only as an implementation detail after proving equivalence. This avoids special-casing `display: contents` and keeps counter resolution at layout time, where the required state exists.

## Validation needed when implemented

- `::before` with `display: contents` and `content: counter(n) / 'Chapter ' counter(n)` exposes the resolved alternative text rather than raw visual text.
- Dynamic counter mutations update that alternative text without stale values.
- `display: contents` on both the originating element and pseudo-element does not panic or expose stale metadata.
- `::before`, `::after`, and `::marker` alternative texts remain independent on the same originating element.
