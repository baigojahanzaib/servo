# Accessibility CSS transforms

## Verdict

CSS transforms cannot be exposed by enabling cumulative layout transforms for accessibility bounds. Accessibility already represents scroll offsets as AccessKit affine transforms, while cumulative spatial-tree transforms also contain those scroll offsets, so that path double-counts scrolling and cannot represent transform ordering correctly.

The implemented mechanism instead keeps fragment bounds in their untransformed document coordinate space and exposes each element's own two-dimensional CSS transform as the element accessibility node's local AccessKit transform. The local matrix is recovered from the transform reference frame recorded in the spatial tree, including its frame-origin compensation. AccessKit composes that local transform through the accessibility ancestor chain, which matches the way nested CSS transforms compose through their local coordinate spaces.

Scroll translations are tracked separately from CSS transforms. A direct child of a scroller combines them as `scroll * css`, meaning the element's own CSS transform is applied first and the scroll translation second. Consumer-side ancestor composition then applies any transforms owned by the scroller or other ancestors.

## Validation

Linux compile validation passed with `cargo check -p servo --no-default-features --features harfrust`. Focused runtime validation passed for:

- `test_accessibility_css_transform_translation`
- `test_accessibility_css_transform_origin`
- `test_accessibility_nested_css_transforms_compose`
- `test_accessibility_nested_rotation_and_translation_compose`
- `test_accessibility_untransformed_child_does_not_reapply_parent_transform`
- `test_accessibility_inline_transform_does_not_apply`
- `test_accessibility_individual_transform_properties`
- `test_accessibility_dynamic_css_transform_updates`
- `test_accessibility_css_transform_composes_with_scroll`

These cover raw versus transformed bounds, transform origins, nested non-commuting rotation/translation composition, reference-frame ownership/non-reapplication, non-transformed inline boxes, individual transform properties, dynamic transform mutation/removal, and composition with scrolling.

## Remaining limitations

- Three-dimensional and projective transforms are omitted rather than approximated, because AccessKit transforms are two-dimensional affine matrices.
- Perspective remains unrepresented. It is a spatial-tree property of the parent rather than a transform owned by the transformed element and is generally projective.
- Sticky-position spatial offsets remain unrepresented independently of CSS transforms.
- Animated transforms use the layout-recorded reference-frame matrix; compositor-only animation state is not synchronized into accessibility geometry.
- The accessibility and spatial trees are not isomorphic in every possible anonymous-box case. The implementation deliberately keys ownership from the element's own box fragment and effective transform style rather than copying whatever reference frame a descendant fragment happens to inherit.
