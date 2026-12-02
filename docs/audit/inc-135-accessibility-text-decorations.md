# Increment 135: accessibility text decorations

## Finding

Static text did not expose underline or strikethrough decoration. accesskit_macOS exposes AccessKit text decorations as macOS text attributes, so visual deletion/link-style cues were unavailable to assistive technology.

## Change

Text accessibility nodes now serialize underline and line-through decorations from the computed style of their flat-tree parent, including decoration style and color. Dynamic `style`/`class` mutations now mark the affected subtree for accessibility geometry/property recomputation because parent-derived text attributes can change even when layout metrics do not.

## Verification

Release build on macOS arm64: `test_accessibility_text_decorations` covers initial dotted red underline, dynamic solid green line-through mutation, and underline removal.

## Remaining gaps

CSS text-decoration propagation from block/ancestor inline boxes is not yet represented; this increment reads the nearest flat-tree parent's computed decoration. Overline, spelling/grammar markers, background color, family, and per-character geometry remain open.
