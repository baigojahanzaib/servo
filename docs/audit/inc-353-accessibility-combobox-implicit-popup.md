# inc-353: accessibility combobox implicit popup

Status: implementation prepared locally; PR sequencing waits for the preceding
adapter PR because only one accessibility/accesskit PR should be open at a time.

## Concrete defect

Linux AT-SPI validation exposes native `<select>` as a combo box, but without
popup semantics:

```text
combo box 'Select input' ... states=enabled,expandable,focusable,...
```

Chrome exposes popup state/object attributes for the same control. More
importantly, the platform specifications require popup type semantics:
HTML-AAM maps a drop-down `<select>` to the `combobox` role, and WAI-ARIA says
elements with role `combobox` have an implicit `aria-haspopup` value of
`listbox`.

## Fix

When explicit `aria-haspopup` is absent, expose `HasPopup::Listbox` for
`Role::ComboBox`. Explicit `aria-haspopup` values continue to override the
implicit value; explicit false/empty/invalid values do not fall back to the
implicit listbox because the attribute is present.

Regression coverage extends `test_accessibility_select_value_and_mutation` to
assert the implicit listbox popup on native `<select>`.
