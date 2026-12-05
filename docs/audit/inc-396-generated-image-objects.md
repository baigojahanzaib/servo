# Inc 396: Generated Image Objects

## Mechanism

Chromium exposes CSS-generated images as image accessibility objects even when they have no
alternative text; image-only generated content is not merely dropped from the accessibility tree.
Servo now mirrors that object semantics for generated content whose visual items contain an image
and no meaningful textual item: the virtual generated node uses `Role::Image` regardless of whether
alternative text is present.

When alternative text is present it remains the image object's accessible name. When it is absent,
the image object has no accessible name. Text-only generated content retains the existing `Label`
value representation. Mixed image/text generated content without alternative text still uses the
prior collapsed-text representation because representing it correctly requires an ordered sequence
of sibling text and object nodes.

Image detection is based on computed `content` items before the `/` alternative marker, not on
whether the image has finished loading or produced an image fragment. This keeps the accessible role
stable during resource loading and matches the alternative-text implementation in inc-395.

## Validation

- `cargo check -p servo --no-default-features --features harfrust` passes on Linux.
- `test_accessibility_generated_image_without_alt_text` passes: image-only generated content with no
  alternative text exposes an unnamed `Image` node.
- `test_accessibility_generated_image_alt_text` passes: alternative text remains the image object's
  accessible name.
- `test_accessibility_generated_content_alt_text`, `test_accessibility_generated_content`, and
  `test_accessibility_list_marker_text` pass as regressions.
- Chromium DevTools accessibility-tree control: generated image content is a non-ignored `image`
  object with an empty name when no alternative text is present.

## Remaining limitations

- Mixed text/image generated content without alternative text is still collapsed rather than exposed
  as ordered sibling text and image nodes.
- Multiple generated images are collapsed into one virtual image node.
- `attr()` alternative text and non-string alternative items remain unsupported.
