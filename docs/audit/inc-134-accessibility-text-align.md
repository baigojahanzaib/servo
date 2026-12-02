# Increment 134: accessibility text alignment

## Finding

Static text did not expose CSS text alignment. accesskit_macOS maps AccessKit text alignment to macOS text attributes, so centered/right-aligned/justified presentation was invisible to assistive technology.

## Change

Text accessibility nodes now serialize physical text alignment. Logical start/end values resolve through the parent writing mode; centered, justified, left, and right values map directly. Dynamic style mutations update through the existing layout-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_text_align` covers initial centered text and dynamic right-alignment mutation.

## Remaining gaps

Vertical-writing-mode alignment semantics, decoration, background color, family, and per-character geometry remain incomplete.
