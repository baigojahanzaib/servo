# Increment 204 — ARIA combobox roles

Explicit `role=combobox` now maps to AccessKit combobox roles instead of a generic container.
Text-entry hosts (`input`, `textarea`, and explicitly editable content) serialize as
`EditableComboBox`; non-editable hosts such as buttons serialize as select-only `ComboBox`.
Readonly state remains independent metadata: a readonly text input is still structurally an
editable combobox type with `ReadOnly` exposed separately.

Verification:

- `test_accessibility_aria_combobox_roles`: PASS
- `test_accessibility_interactive_aria_roles`: PASS
- `test_accessibility_generic_aria_names`: PASS
