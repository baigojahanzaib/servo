# Increment 140: accessibility overline

## Finding

Underline and line-through decorations were serialized, but overline was not despite AccessKit and macOS attributed text having an overline concept.

## Change

Text accessibility nodes now serialize overline style and color from the parent's computed text decoration, using the same conservative decoration mapping as underline and strikethrough. Dynamic removal is covered by parent-derived text-attribute damage propagation.

## Verification

Release build on macOS arm64: `test_accessibility_text_overline` verifies dashed RGB serialization and dynamic removal.

## Remaining gaps

CSS text-decoration propagation from block/ancestor inline boxes is still not represented. Spelling/grammar markers and richer range geometry remain open.
