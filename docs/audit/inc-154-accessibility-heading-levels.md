# Increment 154: accessibility heading levels

## Finding

Servo exposed heading roles but omitted hierarchical level information, so assistive technology could not distinguish `h1` through `h6` or ARIA heading levels.

## Change

Heading nodes now serialize AccessKit level metadata. Native `<h1>`-`<h6>` elements use their implicit level, valid explicit `aria-level` values override them, and custom `role="heading"` elements use the ARIA fallback level of 2. ARIA's one-based values are converted to AccessKit's zero-based representation. Dynamic `aria-level` mutations reuse the existing attribute damage path.

## Verification

`test_accessibility_heading_levels` covers native levels, explicit overrides, the custom-heading fallback, and dynamic mutation.

## Remaining gaps

Invalid and out-of-range `aria-level` values currently fall back rather than being clamped. HTML heading-offset/heading-reset behavior is separate CSS/layout work and is not represented here.
