# Increment 199 — color-control accessibility values

Native `<input type=color>` controls now serialize their live normalized color value as AccessKit
`ColorValue`. Values are parsed only in the HTML simple-color `#rrggbb` form and use full opacity;
malformed values remain omitted rather than guessed. Script-driven value mutations refresh the
serialized color through the existing live control-value damage path.

Verification:

- `test_accessibility_color_input_value`: PASS
- `test_accessibility_numeric_and_nontext_input_values`: PASS
- `test_accessibility_native_input_click_actions`: PASS
