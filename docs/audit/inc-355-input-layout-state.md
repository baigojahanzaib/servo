# Increment 355: input layout state

## Finding

Accessibility serialization of any `<input>` could stop before emitting the initial tree. Instrumentation showed serialization entering input form-control properties and stopping while computing the control value. The layout-side implementation reached `HTMLInputElement::value_mode()`, which borrows the script-owned `input_type` cell; layout must not access that cell directly. Text-control selection serialization additionally used a mutable borrow even though it only copied the cached selection range.

## Change

Input type classification needed by layout is now cached in plain cells when the input type changes: value mode, radio/range/number classification, and the existing textual-or-password bit. Layout-side value, radio, and numeric-control accessors use those caches plus layout-safe attribute/value access rather than borrowing `input_type`. Text-control selection now uses an immutable borrow.

## Validation

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `test_basic_accessibility_update` and `test_accessibility_set_text_selection_action` passed locally.
- Input accessibility tests remain timing-sensitive: `test_accessibility_text_input_selection` and mutation-driven input tests can still wait for later tree updates. That is a separate damage/update propagation issue, not evidence that layout may resume borrowing `input_type`.
- No native macOS validation was performed on this Linux VM.
