# Increment 118: accessibility orientation

## Finding

Sliders had no serialized orientation. accesskit_macOS maps AccessKit orientation directly to `AXOrientation`, so native assistive technologies received `AXOrientationUnknown` even though ARIA defines horizontal as the implicit slider orientation and `aria-orientation` can explicitly override it.

## Change

Accessibility serialization now exposes orientation generically:

- valid `aria-orientation` keywords (`horizontal`/`vertical`, ASCII case-insensitive) take precedence;
- sliders default to horizontal when the attribute is absent or invalid;
- scrollbars default to vertical;
- other roles remain undefined unless an explicit valid ARIA value is present.

Attribute mutations reuse the existing accessibility damage path, so orientation changes reserialize dynamically.

## Verification

Release build on macOS arm64:

- `test_accessibility_slider_orientation` passes. It covers implicit horizontal, explicit vertical, undefined spin-button orientation, and dynamic `aria-orientation` mutation.
- Regression tests pass: numeric input values, form-control roles, static text, and click activation.

## Remaining gaps

- Orientation is not yet exposed for select/listbox structures because those structures themselves are not yet implemented.
- CSS writing-mode-dependent range orientation is not yet accounted for.
- Increment/decrement support is handled separately in servo#477.
