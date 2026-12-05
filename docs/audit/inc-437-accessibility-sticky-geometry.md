# Accessibility sticky-position geometry

## Verdict

Sticky positioning cannot be exposed as static layout geometry. `StickyNodeInfo` stores the sticky frame rectangle, margins, and clamping bounds, but the actual sticky offset is calculated from current ancestor scroll offsets and cumulative sticky offsets. Scrolling can therefore change sticky geometry without rebuilding layout or damaging the sticky element's DOM/accessibility node.

Sticky geometry also cannot be exposed through cumulative spatial-tree transforms. Those transforms combine sticky offsets with scroll-node translations and CSS reference frames; accessibility already represents scrolling separately, and the composition order is significant.

## Implemented mechanism

Accessibility uses owner-aware local spatial composition:

1. During layout updates, an element whose principal box created a sticky spatial node records its stable sticky owner fragment identity.
2. The exposed sticky value is only the local sticky offset: the node's cumulative sticky offset minus its parent's cumulative sticky offset. Parent sticky compensation therefore is not applied twice to nested sticky elements.
3. Owned local spatial transforms compose in spatial-tree order. For a sticky element with its own CSS transform, the reference frame is the sticky node's parent, so the AccessKit-local composition is `css * sticky` before any inherited scroll translation.
4. Scroll updates re-evaluate every accessibility node that owns sticky geometry, even when layout and the DOM are unchanged. Unchanged transforms remain diffed away, so unscrolled sticky nodes do not produce extra serialized updates.
5. Spatial node indices are display-list-local. Scroll-only updates therefore re-resolve the owner identity in the current scroll tree rather than retaining a dangling index into a rebuilt vector.

Accessibility bounds remain raw, untransformed CSS-pixel geometry. Consumers compose the exposed AccessKit transforms through ancestor nodes as before.

## Validation

Linux accessibility tests cover:

- a sticky article initially below the scrollport top sticking during downward scroll and returning to its unstuck position when scrolled back;
- dynamic conversion from static to sticky and back at a nonzero scroll offset;
- owner re-resolution after an unrelated transform inserts a spatial node earlier in a rebuilt scroll tree;
- composition of a transformed scroller, its scroll translation, and a sticky descendant;
- existing CSS-transform, scroll-visibility, and bounds regressions.

## Limitations

Servo currently does not create a sticky spatial node when the sticky element itself is a direct descendant of its own transform reference frame: `build_sticky_frame_if_necessary` returns early when reference-frame construction resets `scroll_frame_size`. Consequently a directly transformed sticky element is not visually sticky either, and accessibility has no sticky compensation to expose. Fixing that is a layout/display-list mechanism issue, not an accessibility serialization issue.

Sticky compositing animations or scroll state that has not been synchronized back into layout's scroll tree are not represented. Three-dimensional and projective CSS transforms remain omitted independently of sticky geometry.
