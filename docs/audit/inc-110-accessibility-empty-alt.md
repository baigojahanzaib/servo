# Increment 110: empty image alt text

## Finding

In HTML accessibility semantics, `alt=""` is intentional presentational markup: the image should be ignored by assistive technology rather than exposed as an unnamed image. A missing `alt` attribute is different and still represents a potentially meaningful image with missing alternative text.

## Implementation

Images with a present empty-string `alt` attribute now map to `GenericContainer` instead of `Role::Image`. AccessKit consumers filter generic containers from the platform-facing tree. Changing `alt` dynamically uses the existing attribute-damage path, so an image can become exposed when nonempty alternative text is added.

## Verification

Release-build `test_accessibility_empty_alt_image_is_presentational` verifies that an empty-alt image is not exposed as `Role::Image`, then mutation to nonempty alt exposes it with the correct accessible name.

## Remaining gaps

- Whitespace-only alt text is still treated as nonempty; the HTML/spec nuance needs confirmation before changing it.
- `title` fallback and missing-alt repair heuristics remain incomplete.
