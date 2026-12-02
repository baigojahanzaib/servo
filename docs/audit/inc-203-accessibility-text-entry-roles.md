# Increment 203 — ARIA text-entry roles

Explicit `role=textbox` now maps to AccessKit `TextInput`, with `aria-multiline=true` refining it
to `MultilineTextInput`; `role=searchbox` maps to `SearchInput`. The multiline refinement is
computed from live attributes, so removing or changing `aria-multiline` updates the serialized
role rather than freezing the initial token mapping.

Verification:

- `test_accessibility_aria_text_entry_roles`: PASS
- `test_accessibility_interactive_aria_roles`: PASS
- `test_accessibility_generic_aria_names`: PASS
- `test_accessibility_form_control_roles`: PASS
