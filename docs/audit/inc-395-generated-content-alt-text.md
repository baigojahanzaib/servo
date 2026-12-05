# Inc 395: Generated Content Alternative Text

## Mechanism

CSS Generated Content allows alternative text after a slash, as in
`content: "\25BA" / ""` or `content: url(star.png) / "New!"`. The specification requires this
alternative text, rather than the visual generated content, to be used for speech output. An empty
alternative string explicitly marks decorative generated content.

Stylo already parsed this syntax behind `layout.css.content.alt-text.enabled`, but the preference was
disabled. Enabling it without layout changes would have rendered the alternative text as part of the
visual content, so layout generation now consumes only content items before `alt_start`. The items
after `alt_start` remain available in computed style as accessibility metadata.

Accessibility extraction now reads the pseudo-element's computed content items. When alternative
text is present, concatenated string items replace the rendered generated text in the virtual
generated accessibility node. Empty alternative text suppresses that node. Because alternative text
does not necessarily correspond one-to-one with rendered glyphs, per-character positions and widths
are withheld whenever it is used. Bounds still describe the visual generated-content area.

This also covers generated images: when the visual content list contains an image and alternative
text is present, the virtual generated node is exposed as `Role::Image` with the alternative text as
its accessible name rather than as a text value. This matches a Chromium DevTools accessibility-tree
control for both image-only and mixed text/image generated content. Image detection uses the computed
content items rather than waiting for image fragments, so the role is stable while the image loads.

## Validation

- `cargo check -p servo --no-default-features --features harfrust` passes on Linux.
- `test_accessibility_generated_content_alt_text` passes: `content:'*' / 'required'` exposes
  `"required"`, does not expose `"*"`, and withholds character geometry.
- `test_accessibility_generated_content_empty_alt_text` passes: `content:'\\25BA' / ''` leaves only
  the real text exposed while the visual glyph still affects layout.
- `test_accessibility_generated_image_alt_text` passes: image-only generated content exposes an
  `Image` node named `"New!"` even though no text fragment exists.
- `test_accessibility_generated_content_dynamic_alt_text` passes: changing classes updates the
  exposed alternative text in place.

## Remaining limitations

- `attr()` is not supported in `content` or generated-content alternative text; stylo's content-item
  model currently has no attr item.
- Alternative text containing non-string item kinds is ignored because the current parser only
  produces string items after the slash.
- Mixed text/image generated content without alternative text is still collapsed into one virtual
  text node rather than an ordered sequence of text and embedded-object nodes.
- Generated images without alternative text are not yet exposed as image objects.
