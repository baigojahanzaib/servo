# Increment 124: accessibility empty text-control carets

## Finding

Empty text controls had no editable text run with a serialized empty value, so a focused empty input could not expose a caret position. Whitespace-only control text was also hidden by the static-text rule even though spaces are meaningful editable content.

## Change

User-agent widget text is now serialized even when empty or whitespace-only. It is also updated without requiring layout damage because an empty text node may have no layout box. Text-control selection resolution now chooses the visible or placeholder-hidden text run whose value exactly matches the control value, rather than requiring exactly one visible text run. This preserves caret access when placeholder text is displayed alongside the logically empty editor.

Dynamic control text was re-tested during this increment and already updates correctly; the earlier suspicion of a persistent dynamic-text lag was not reproduced.

## Verification

Release build on macOS arm64:

- `test_accessibility_empty_input_caret` passes for an empty input with placeholder text, verifying a caret at character index 0 in the empty editable text run.
- `test_accessibility_dynamic_input_text_updates` passes as a regression test for live control text replacement.
- Regression tests pass: existing text-input selection, SetTextSelection action, and text character lengths. The pre-existing static-whitespace test remains stale because it still expects static text to use `Role::TextRun` rather than the current `Role::Label` mapping.

## Remaining gaps

- Multi-run textarea layout, static document selections, position-node validation, line structure, and character positions/widths remain unsupported.
- Select option/listbox structure is still absent.
