# Increment 122: accessibility SetTextSelection

## Finding

Text controls could expose caret and selection positions, but assistive technology could not move them. AccessKit/macOS requires `Action::SetTextSelection` before it exposes mutable selected-range behavior.

## Change

Enabled text inputs, multiline text inputs, and password inputs now advertise `Action::SetTextSelection`. Password inputs are also included in selection serialization, matching AccessKit's password-input model.

`Window::handle_accessibility_actions` now handles `ActionData::SetTextSelection` for input and textarea targets. Grapheme indexes are converted back to UTF-8/rope positions with Unicode grapheme segmentation, preserving selection direction from anchor/focus ordering. The existing shared-selection path then updates layout and accessibility damage.

The initial implementation intentionally targets single-run text controls. Inner `TextPosition` node IDs are carried through but are not yet validated against the control's text-run child; multi-run and static document selections need a broader position-node-to-DOM mapping.

## Verification

Release build on macOS arm64:

- `test_accessibility_set_text_selection_action` passes. It moves a backward selection over grapheme positions 1..2 in `e\u0301🦀` and verifies DOM UTF-16 selection `2,4` with direction `backward`.
- Regression tests pass: existing text-input selection, word-start serialization, and link click activation.

## Remaining gaps

- Empty controls still lack serialized caret positions because placeholder text is not editable text.
- Multi-run textarea layout, static document selections, position-node validation, line structure, and character positions/widths remain unsupported.
- Dynamically replaced control text can still lag in the accessibility tree until a later layout/accessibility update.
