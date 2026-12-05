# inc-368: CSS mask-image rendering dig

## Status

Implementation-scale blocker confirmed. No production change is retained.

## Finding

`mask-image` remains non-rendering because neither Servo nor the currently
used WebRender version has a complete alpha-mask path for ordinary box/quad
content. Servo does have enough layout/display-list infrastructure to Rasterize
a mask and express it as a WebRender image clip, but WebRender 0.70.1 rejects
that representation for ordinary rectangles at multiple independent layers.

## Mechanism evidence

A local experimental implementation:

1. made non-`none` mask images establish stacking contexts;
2. stored a resolved single-layer linear-gradient mask in the layout clip;
3. rasterized that gradient into an RGBA alpha texture;
4. uploaded it through the existing `upload_clip_mask_image` path;
5. expressed it as a WebRender `ImageMask` clip.

The exact compile passed, but runtime validation of a simple red box with
`mask-image: linear-gradient(90deg, black, transparent)` crashed WebRender:

```text
bug: image-masks not expected on rect/quads
```

An experimental registry-only patch forced the quad path to fall back to the
legacy path. After a complete WebRender rebuild, validation advanced to:

```text
bug: masks not supported on old segment path
```

Treating image masks as non-segmentable clips advanced validation one layer
further, but WebRender then hit:

```text
batch.rs: internal error: entered unreachable code
```

inside clip batching for `ClipItemKind::Image`.

## Interpretation

This is not a missing Servo pref or a small display-list wiring bug. WebRender
0.70.1 does not currently implement image-mask clips for the rect/quad path:
the quad fast path rejects them, the legacy segmentation path rejects them, and
clip batching has no active population path for textured image-mask instances.
Although `image_mask_instances` fields exist in WebRender's clip batching data
structures, no complete implementation path was found.

The experimental registry patch was not retained. The Servo display-list
prototype was also not retained because it would crash rather than merely fail
to render when the mask pref is enabled.

## Correct implementation shape

A production fix needs real WebRender support for image masks on quad/brush
content, or a different compositing design that applies the mask to an isolated
picture after rasterization. Either approach is upstream-scale renderer work,
not a small Servo layout patch. Partially wiring Servo without that renderer
support is unsafe because ordinary masked boxes crash the render backend.
