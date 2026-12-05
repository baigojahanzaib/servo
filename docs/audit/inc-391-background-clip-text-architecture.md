# Increment 391 — background-clip:text implementation architecture

## Root cause refinement

Inc-198 verified the user-visible defect: `background-clip:text` with transparent text renders
the background as a solid block while the glyphs disappear. Source inspection refines the engine
state:

- Servo's static stylo preference `layout.css.background-clip.text.enabled` is `false`, so the
  standard `background-clip: text` declaration is not enabled for web content.
- Simply enabling that preference is unsafe: layout's background clipping code treats
  `Clip::Text` as `unreachable!()` because no clipping implementation exists.
- The painting-area calculation currently groups `Clip::Text` with the border box. That fallback
  explains the solid rectangle shape if the value reaches layout, but it is not an implementation
  of text clipping.

## Why this is architectural

Correct rendering needs the element background composited through the alpha mask of the
foreground text. Servo currently paints box backgrounds before the text fragments produced by
descendant inline layout, and no display-list object represents “all text belonging to this
element subtree” as a mask. A correct implementation therefore needs a two-pass or precomputed
mask mechanism correlated across box and inline-fragment boundaries, including nested inline
content, line fragmentation, text transforms, font fallback, scrolling/clipping, and paint-order
interactions. WebRender image masks can consume rasterized alpha data, but layout does not yet
generate glyph coverage masks.

This is graphics-pipeline work, not a small CSS parsing patch. Enabling the stylo preference or
substituting an average background color would only exchange invisible/solid-block output for
non-spec output and is not a mechanism-level fix.

## Recommendation

Keep the feature disabled and the compatibility entry documented as a known limitation until a
dedicated glyph-mask compositing implementation is undertaken. Inc-198 remains the user-visible
impact assessment; this increment adds only the implementation boundary.
