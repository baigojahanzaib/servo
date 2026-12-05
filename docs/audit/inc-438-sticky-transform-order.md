# Sticky-position and CSS-transform order

## Evidence

Chromium keeps sticky positioning active when the sticky element itself has a CSS transform. A probe with an 80×20 `position: sticky; top: 0` article in a 100×100 scroller, `transform-origin: 0 0`, and `transform: rotate(90deg)`, after scrolling to 100, produced bounding geometry `x=-20, y=0, width=20, height=80`.

If the +100px sticky compensation were composed inside the element's transform, rotation would turn that vertical compensation into horizontal displacement and the article would remain vertically scrolled out of the scrollport. The observed geometry instead matches applying the element transform first and then composing sticky compensation outside it. Scale and translation probes also stuck at the scrollport top.

## Verdict

For an element which owns both a CSS transform and sticky compensation, the correct accessibility composition is `sticky * css`: the CSS transform maps the element's untransformed geometry first, and sticky compensation is a position adjustment outside that element-local transform. This only concerns the element's own transform; transforms of scrolling or containing ancestors still compose outside the whole sticky element through normal ancestor composition.

Servo currently avoids this case entirely: reference-frame construction resets `scroll_frame_size`, and `build_sticky_frame_if_necessary` returns before creating a sticky spatial node. Consequently the element is not visually sticky either. Simply removing that early return would not be correct, because the current construction order would create the sticky node inside the element's reference frame and calculate constraints in the wrong coordinate space. A layout fix must represent sticky compensation outside the element-owned transform reference frame, or otherwise perform inverse-aware constraint and compensation calculations.

The accessibility composition order is corrected even though this combined case is currently unreachable in Servo layout. Existing reachable cases — sticky descendants of transformed scrollers — are unaffected because the ancestor transform composes outside the entire scroller subtree.
