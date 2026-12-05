# Sticky positioning in shared-perspective contexts

## Evidence

Chromium keeps sticky positioning active when a transformed sticky element is the child of an element with a `perspective` property. In a 100×200 scrollport using the sticky-transform WPT dimensions (`top: 50`, 100×100 sticky box, scroll position 200), Chromium produced:

- parent `perspective: 300px` plus child `rotateX(60deg)`: offset 71.8467 from the scrollport top;
- parent `perspective: 300px` plus child `perspective(3px) translateZ(1px)`: offset 24.8744;
- parent `perspective: 300px` plus child `translateZ(0)`: offset 50.

CSS Transforms computes accumulated 3D matrices from the element transform, the offset from its parent (including scroll offsets), and the parent's perspective. Sticky compensation is a visual-formatting offset, so it belongs in that offset rather than being disabled.

## Implemented mechanism

When a transformed sticky element has an ancestor perspective node, layout now creates the sticky spatial node below that perspective node and places the element-owned transform reference frame below the sticky node:

```text
scrolling ancestor → shared perspective → sticky compensation → element transform → contents
```

This preserves two independent ordering requirements at once:

1. sticky compensation remains outside the element's own CSS transform;
2. the resulting compensated and transformed position participates in the parent's shared perspective projection.

Without a shared perspective node, the previously implemented chain remains `scrolling ancestor → sticky compensation → element transform`.

## Validation

Focused Linux webview integration tests reproduce the Chromium-measured offsets above and pass for all three cases. Regression coverage for ordinary transformed sticky geometry and transformed-sticky hit testing also passes. A separate real-input test verifies that the center of the perspective-projected stuck article remains hit-testable through the perspective → sticky → element-transform chain.

The existing `3dtransform-and-position-sticky` WPTs are reftests without a scroll container; they exercise 3D scene intersection, not dynamic sticky compensation. Direct WPT execution remains blocked by the servoshell `accesskit_atspi_common` incompatibility documented in `inc-439-transformed-sticky-layout.md`, so WPT metadata is unchanged.

## Limitations

Accessibility still omits projective/3D transforms independently of sticky positioning. The visual/layout behavior can nevertheless be correct. Deeply nested preserve-3d intersection painting is not covered by the new geometry tests.
