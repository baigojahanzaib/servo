# Increment 204 — paint-worklet break point pinned: image resolution returns NotImplementedYet

## The exact break (source-pinned)

`components/layout/context.rs:323` in `resolve_image`:

```rust
// TODO: Add support for PaintWorklet and CrossFade rendering.
Image::PaintWorklet(_) => Result::Err(ResolveImageError::NotImplementedYet),
```

Every `paint(name)` in CSS image position (background-image et al) resolves
through this arm and is dropped before display-list building. Explains inc-200's
empirical result exactly: modules load, registerPaint succeeds, nothing renders.

## What is NOT broken (important for sizing)

The painter pipeline itself is substantially wired end-to-end:
- script side: PaintWorkletGlobalScope, invoke_a_paint_callback, registration
- layout side: `Painter::draw_a_paint_image` (layout_impl.rs:2417) fully
  implemented as a trait forwarding to the script-side painter
- the missing piece is only the RESOLUTION GLUE: in resolve_image, look up the
  registered painter by name, invoke draw_a_paint_image at the element's size,
  and upload the resulting pixels as a display-list image.

## Sizing assessment

The pixel-upload step is the significant machinery: draw_a_paint_image returns
raw pixels (DrawAPaintImageResult) which must become a webrender image key —
either through the image cache or a direct upload path. CrossFade is in the
same TODO. Estimate: ~1 day lane-scale for someone already inside layout's
image pipeline, more otherwise. Value: LOW-MODERATE — paint worklets are rare
on real sites (design-system flourishes; graceful degradation to no-background).
Recommendation: defer unless scoreboard evidence shows real-site dependence;
the pin above makes the eventual fix a paint-by-numbers exercise.

## Bonus note

`Image::CrossFade` same arm — cross-fade() image function also unimplemented,
same resolution path, same fix shape.
