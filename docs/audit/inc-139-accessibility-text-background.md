# Increment 139: accessibility text background color

## Finding

Static text exposed foreground color and font attributes, but not the element background color. macOS includes background color in attributed accessibility text, allowing assistive technology to preserve highlight-like visual distinctions.

## Change

Text accessibility nodes now serialize their parent's non-transparent computed background color. Transparent backgrounds clear the optional AccessKit property. Dynamic style mutations are covered by the parent-derived text-attribute damage propagation already present in the engine.

## Verification

Release build on macOS arm64: `test_accessibility_text_background_color` verifies an RGB background and dynamic removal when the background becomes transparent.

## Remaining gaps

Backgrounds inherited visually from block ancestors are not propagated to inline text; this only reflects the nearest flat-tree parent's own background. Overline, spelling/grammar markers, and richer range geometry remain open.
