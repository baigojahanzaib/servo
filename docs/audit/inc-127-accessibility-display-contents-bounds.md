# Increment 127: accessibility display-contents bounds

## Finding

Elements with `display: contents` were exposed to accessibility without bounds because they generate no box of their own. Other browser engines expose the union of their rendered descendants' geometry. Without this, macOS assistive technology cannot position or focus the exposed element even though its children have usable geometry.

## Change

Box-area queries now treat nodes whose layout rendering type is `DelegatesRendering` as the recursive union of their flat-tree children's box areas. This covers `display: contents` without affecting `display: none`, which has no rendered descendants. The implementation builds on text-fragment geometry so inline static text inside a display-contents element contributes real bounds.

## Verification

Release build on macOS arm64:

- `test_accessibility_bounds_for_display_contents` passes and verifies that the display-contents element bounds equal the bounds of its static-text child.
- Regression tests pass for ordinary element bounds, display-none bounds omission, and wrapped static text.

## Remaining gaps

- Nested or mixed content unions are covered structurally, but CSS transforms are still excluded from accessibility geometry.
- Per-character positions and widths remain unimplemented.
