# Transformed sticky layout

## Verdict

Servo previously disabled sticky positioning whenever a reference frame interrupted the containing-chain scroll-frame size. In particular, a `position: sticky` element with its own CSS transform never created a sticky spatial node, so it was not visually sticky. This contradicts CSS sticky semantics and the existing WPT coverage in `css/css-position/sticky/position-sticky-transforms.html` and `position-sticky-transforms-translate.html`.

## Implemented mechanism

Sticky compensation is a position adjustment outside the sticky element's own transform. When a transformed element is also sticky, layout now creates the sticky spatial node before creating the element-owned transform reference frame. The resulting spatial order is:

```text
scrolling ancestor → sticky compensation → element transform reference frame → contents
```

The sticky node is not used as the containing spatial node for the element's contents; those remain inside the reference frame. This preserves the element transform while making the reference frame inherit the sticky compensation.

Reference frames now propagate the enclosing scroll-frame size instead of resetting it. This allows sticky descendants of transformed containers to resolve sticky insets and create sticky nodes. Their compensation remains inside the ancestor transform, as required because the ancestor transform visually applies to the whole subtree.

Accessibility recognises both ownership shapes:

- an untransformed sticky element whose fragment spatial node is the sticky node;
- a transformed sticky element whose fragment spatial node is the reference frame and whose parent sticky node has the same owner fragment identity.

The accessibility composition remains `sticky * css` for the same element, matching the Chromium evidence in `inc-438-sticky-transform-order.md`.

## Validation

Linux focused accessibility/runtime tests pass for:

- translated sticky element: AccessKit geometry `x=10,y=0,width=80,height=20` after scrolling, and visual `getBoundingClientRect` offset 0 from the scrollport top;
- rotated sticky element: AccessKit geometry `x=-20,y=0,width=20,height=80`, and visual offset 0, proving compensation composes outside the rotation;
- sticky element inside a translated container: visual and AccessKit offset 100, proving compensation composes inside ancestor transforms;
- existing sticky scroll, dynamic sticky conversion, spatial-tree rebuild, and transformed-scroller coverage.

A direct WPT run could not be performed because the servoshell build is blocked by an unrelated `accesskit_atspi_common-0.21.1`/`accesskit` type incompatibility (`is_busy()` is `Option<bool>` while the crate expects `bool`). The same visual assertions are nevertheless covered through in-process `getBoundingClientRect` runtime tests.

## Limitations

Sticky elements inside shared-perspective 3D rendering contexts intentionally retain the previous disabled behavior. The correct interaction between sticky constraints and shared perspective requires separate evidence and design.

Three-dimensional or projective element transforms remain omitted from accessibility transforms independently; layout and visual sticky positioning can still be correct for those cases.
