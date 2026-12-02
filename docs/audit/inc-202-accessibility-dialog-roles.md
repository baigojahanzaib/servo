# Increment 202 — ARIA dialog roles

Explicit `role=dialog` and `role=alertdialog` now map to AccessKit `Dialog` and `AlertDialog`.
The existing generic ARIA-name mechanism supplies author-provided labels, so the roles are no
longer dropped to generic containers merely because they require author naming.

Verification:

- `test_accessibility_aria_dialog_roles`: PASS
- `test_accessibility_interactive_aria_roles`: PASS
- `test_accessibility_generic_aria_names`: PASS
