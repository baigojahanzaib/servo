# Increment 133: accessibility text color

## Finding

Static text font attributes did not include foreground color. accesskit_macOS exposes AccessKit foreground color as a macOS text attribute, so visual color cues were invisible to assistive technology.

## Change

Text accessibility nodes now serialize the computed foreground color after conversion into legacy sRGB. Style mutations update through the existing layout-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_font_attributes` covers initial red text, dynamic blue mutation, and regression coverage for font size/weight/italic state.

## Remaining gaps

Background/highlight color, underline, strikethrough, family, alignment, and per-character geometry remain unimplemented.
