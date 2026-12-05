# Accessibility CSS-transform bounds

## Verified failure

A minimal accessibility test with:

```html
<div style="position:absolute;left:0;top:0;width:100px;height:20px;transform:translate(30px,40px)">moved</div>
```

exposes the div at `0,0 100x20` rather than `30,40 100x20`; its generated text child is likewise untransformed. The layout code still explicitly omits `BoxAreaInclusion::Transforms` when computing accessibility bounds.

## Why the obvious fix is wrong

`process_box_area_request` can already apply `BoxAreaInclusion::Transforms`, but that uses `ScrollTree::cumulative_node_to_root_transform`. Servo's spatial tree folds three different mechanisms into that cumulative matrix:

1. CSS reference-frame transforms;
2. scroll-node translations;
3. sticky-position offsets.

Accessibility separately represents scroll offsets: `set_scroll_offset` writes scroll state and applies an AccessKit affine translation to every direct child of the scrolled accessibility node. Therefore applying the cumulative spatial transform to bounds would double-count scrolling.

Simply recomputing the same cumulative chain with every scroll offset treated as zero is still not generally correct. Matrix multiplication is not commutative, and CSS reference frames can appear inside, outside, or between scroll frames. A single scroll-free matrix applied to every node cannot in general reproduce the ordered composition that the accessibility tree obtains by inheriting separate scroll-container transforms.

AccessKit's node transform is a 2D affine. CSS transforms may be perspective or otherwise non-affine. Even if decomposition succeeds for common affine cases, a correct implementation must define a graceful policy for projective transforms rather than serializing a misleading affine.

## Required architecture

Implement transforms as per-accessibility-node spatial relationships, not as a wholesale cumulative root transform:

- expose or compute each fragment's transform relative to the nearest relevant parent spatial/accessibility scope;
- associate CSS reference-frame transforms with the accessibility node that owns the transformed fragment, including transform-origin compensation;
- keep scroll offsets in their existing AccessKit scroll-container transforms;
- include sticky offsets as their own ordered spatial component rather than treating them as CSS transforms;
- compose affine transforms down the accessibility tree in the same order as the spatial tree;
- for non-affine/projective transforms, either compute conservative outer bounds without claiming affine geometry or omit transform geometry explicitly.

This likely requires additional spatial-tree query support because the current public API exposes only cumulative transforms, while the individual reference-frame node-to-parent transform and its DOM/fragment owner are not exposed in the form accessibility needs.

## Status

Do not enable `BoxAreaInclusion::Transforms` in accessibility as-is. That would fix simple translated elements but regress scrolled content by double-applying scroll offsets. The failing probe was not committed because there is no correct implementation yet.
