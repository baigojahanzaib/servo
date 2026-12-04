# inc-353: accessibility combobox implicit popup

Status: fixed and validated end-to-end on Linux AT-SPI.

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

## Linux AT-SPI validation

Exact validation output is `/home/ubuntu/wltest/inc353-atspi.txt`. The native
`<select>` now exposes both popup state and the listbox popup object attribute:

```text
combo box 'Select input' children=0 | states=enabled,expandable,focusable,sensitive,showing,visible,has-popup; attrs=haspopup:listbox,id:select
```

The same run preserves prior fixes: explicit menu popup semantics remain
`haspopup:menu`, and exposed static text remains AT-SPI role `static` with
exact Text-interface contents.
