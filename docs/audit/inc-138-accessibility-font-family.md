# Increment 138: accessibility font family

## Finding

Text exposed font size, weight, italic style, color, decorations, alignment, language, and direction, but not font family. macOS can include font-family information in attributed accessibility text.

## Change

Static text now serializes the first specified font family from its parent's computed font style. Named families use the family name; generic families use their CSS generic keyword.

## Verification

Release build on macOS arm64: `test_accessibility_font_family` covers generic monospace serialization.

## Remaining gaps

This reports the requested CSS family, not necessarily the concrete font selected after fallback or font substitution. Background/highlight color, overline, spelling/grammar markers, and richer range geometry remain open.
