# Increment 109: accessibility image ARIA names

## Scope

Complete image accessible-name precedence for the common ARIA path: `aria-labelledby`, then `aria-label`, then `alt`.

## Implementation

The layout DOM accessible-name helper now exposes the ARIA-only portion separately from host-language label fallback. Image serialization uses that ARIA-only name before falling back to `alt`; unlike form controls, images are not labelable elements, so `<label for>` does not apply.

## Verification

Release-build coverage extends `test_accessibility_image_alt_name_and_mutation` with an image whose `aria-labelledby` name overrides its `alt` text.

## Remaining gaps

- Dynamic text mutations inside arbitrary `aria-labelledby` targets do not yet propagate accessibility damage to dependent images or controls.
- Empty `alt=""` should be treated as presentational/ignored.
- `title` and deeper host-language fallback rules remain incomplete.
