# Inc 104: accessibility form-control roles

## Change

Native form controls previously reached the accessibility tree mostly as generic containers. This increment maps the control element and input type to the platform role:

- text-like `input` types use the corresponding AccessKit text-input role (`TextInput`, `SearchInput`, `EmailInput`, `UrlInput`, `PhoneNumberInput`, `PasswordInput`, date/time variants);
- `number` uses `SpinButton`, `range` uses `Slider`, `color` uses `ColorWell`;
- `checkbox` and `radio` use their toggle roles;
- button-like inputs (`button`, `submit`, `reset`, `image`, `file`) use `Button`;
- `textarea` uses `MultilineTextInput` and `select` uses `ComboBox`.

## Verification

Release-build test:

```text
cargo test -p servo --test accessibility test_accessibility_form_control_roles --release -- --nocapture
```

Result: passed. The test builds one page containing text, checkbox, range, textarea, and select controls and verifies that all five expected roles are present in the accessibility tree.

## Remaining form-control gaps

This is role exposure only. Still missing:

- accessible names from associated `<label>` elements and most ARIA naming rules;
- dynamic values typed into text controls (the layout-safe `value` attribute does not reflect script-internal text-control state);
- dynamic checked/selected state after user interaction;
- disabled, required, readonly, placeholder, min/max/step, and orientation serialization;
- text-selection and editing actions;
- option/listbox structure for `select` controls.

These should be implemented as a follow-up state/property serialization increment rather than by weakening the role mapping.
