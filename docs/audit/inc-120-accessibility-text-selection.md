# Increment 120: accessibility text-control selection

## Finding

Focused text inputs exposed their value and editable role, but did not serialize caret or selection positions. macOS consumers therefore could not expose `AXSelectedTextRange`, insertion-point location, or selected text through AccessKit's text-range implementation.

## Change

Text inputs and textareas now expose live control selection state to layout. Textarea focus and blur events also refresh that shared selection state, matching input behavior. Selection changes mark the control's accessibility node dirty and wake rendering even when the text itself did not change. During accessibility-tree finalization, a control with exactly one visible text run serializes an AccessKit `TextSelection` whose positions target that text run. UTF-32 control offsets are converted to grapheme-cluster character indexes, matching AccessKit's `character_lengths` model.

The initial implementation uses the sorted selection range. It does not yet preserve backward selection direction because the existing layout-safe control state does not carry direction.

## Verification

Release build on macOS arm64:

- `test_accessibility_text_input_selection` passes. It selects the first two UTF-16 code units of `e\u0301🦀` and verifies that the exposed focus position is character index 1, after the single combined grapheme.
- Regression tests pass: link click activation and numeric input values.

## Remaining gaps

- `SetTextSelection` actions are not yet handled, so assistive technology can read but not yet move the caret or selection.
- Empty controls and placeholder display text do not expose a caret because there is no real editable text run to target.
- Dynamically replaced control text can lag in the accessibility tree; the shadow text node may remain present without updated rendered text until a later layout/accessibility update.
- Multi-run textarea text, line structure, character positions/widths, word starts, selection direction, and static document selection remain unsupported.
