# Transformed sticky hit testing and clipping

## Verdict

The reordered spatial chain for a transformed sticky element is compatible with WebRender hit testing and scroller clipping when the reference-frame clip wrapper remains in the original scroll-parent coordinate space:

```text
scrolling ancestor → sticky compensation → element transform reference frame → contents
```

The sticky node must be the reference frame's spatial parent so hit testing and painting see the compensated position. The captured ancestor clip must not be moved into the sticky node: sticky compensation is what positions the element inside the scrollport clip, while the clip itself remains fixed in the scrolling ancestor's coordinate space.

## Validation

`test_transformed_sticky_hit_testing_after_scroll` constructs a sticky article in a scroller beginning at viewport y=50. After scrolling, sticky compensation places the article's layout position at the scrollport top, while `transform: translate(10px, -15px)` moves the visual/hit-test geometry to viewport y=35 through y=55. The scroller clips everything above y=50.

The test verifies both sides of the behavior with real input events:

- clicking viewport `(20, 40)` does not hit the article even though the transformed border box geometrically covers that point outside the scrollport clip;
- clicking viewport `(20, 52)` hits the visible unclipped remainder inside the scrollport.

The test passes on Linux against the transformed-sticky layout implementation. Because input hit testing is performed by WebRender against the retained spatial/clip scene, this covers the same scene structure used for painting.

## Limitations

This is integration coverage, not a substitute for running the sticky-transform WPTs. Direct WPT execution remains blocked by the unrelated servoshell `accesskit_atspi_common` type incompatibility documented in `inc-439-transformed-sticky-layout.md`.
