# Increment 125: accessibility placeholder and title names

## Finding

Form-control accessible names stopped at `aria-labelledby`, `aria-label`, and associated `<label>` elements. Controls whose only usable naming fallback was a nonempty `placeholder` or `title` were exposed to macOS accessibility without a useful name.

## Change

The layout-safe accessible-name computation now falls back to normalized nonempty `placeholder` text for input and textarea controls, then to normalized nonempty `title` text. Explicit ARIA names and associated labels keep precedence, matching the accessible-name fallback ordering relevant to these controls.

## Verification

Release build on macOS arm64:

- `test_accessibility_form_control_placeholder_title_names` passes, covering whitespace normalization, placeholder fallback, title fallback, ARIA precedence, and dynamic placeholder mutation.
- Regression tests pass for form-control names and empty-input caret exposure.

## Remaining gaps

- This is still not the full accessible-name algorithm: embedded-control exclusion, visibility rules, recursive `aria-labelledby` cycles, `alt` interactions outside images, and host-language rules for additional roles remain incomplete.
- Select option/listbox structure remains absent.
