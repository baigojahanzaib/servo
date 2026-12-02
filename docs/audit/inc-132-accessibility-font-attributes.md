# Increment 132: accessibility font attributes

## Finding

Static text had content, segmentation, selection, language, and bounds, but no typographic attributes. accesskit_macOS exposes font size, weight, and italic state as macOS text attributes, so assistive technology could not distinguish emphasis or heading-like visual weight from plain text.

## Change

Text accessibility nodes now serialize font size, font weight, and italic state from the computed style of their flat-tree parent element. Style mutations update through the existing layout-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_font_attributes` covers initial font size/weight/italic exposure and dynamic font size/style mutation.

## Remaining gaps

Underline, strikethrough, color, family, alignment, oblique-angle mapping, and per-character geometry remain unimplemented.
