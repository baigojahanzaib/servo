# Accessibility sticky-position geometry

## Verdict

Sticky positioning cannot be exposed as static layout geometry. `StickyNodeInfo` stores the sticky frame rectangle, margins, and clamping bounds, but the actual sticky offset is calculated from the current ancestor scroll offsets and cumulative sticky offsets. Scrolling can therefore change sticky geometry without rebuilding layout or damaging the sticky element's DOM/accessibility node.

Sticky geometry also cannot be exposed through cumulative spatial-tree transforms. Those transforms combine sticky offsets with scroll-node translations and CSS reference frames; accessibility already represents scrolling separately, and the composition order is significant.

The correct mechanism is owner-aware local spatial composition:

1. Identify the spatial node chain owned by the sticky element's principal box. A single element can own both a transform reference frame and a sticky spatial node.
2. Extract only the local sticky offset, not cumulative sticky offsets. The local value is the difference between the node's cumulative sticky offset and its parent's cumulative sticky offset.
3. Compose owned local spatial transforms in spatial-tree order. For a sticky element with its own CSS transform, the transform reference frame is the sticky node's parent, so the AccessKit-local composition is `css * sticky` before combining any inherited scroll translation.
4. Re-evaluate sticky offsets whenever any relevant scroll offset changes, even if layout and the DOM are unchanged. The existing accessibility scroll path only reapplies stored child translations, so it needs a scroll-tree-aware sticky invalidation/update path rather than reusing stale per-node transforms.

## Required probe

A minimal regression probe is a sticky article at the top of a scroller. After scrolling downward by the sticky displacement, the raw accessibility bounds remain unchanged, the scroll translation alone would place the article above the viewport, and the sticky compensation must compose with it so the consumer bounding box remains at the scroller's top edge.

## Remaining design question

The update path needs an owner mapping from spatial sticky nodes to accessibility nodes. Fragments expose spatial node IDs and style can identify `position: sticky`, but scroll-only updates currently do not call the layout-dependent node update path. The implementation should either compute sticky transforms while applying scroll-tree updates or record sticky ownership during layout and invalidate those accessibility nodes alongside scroller updates.
