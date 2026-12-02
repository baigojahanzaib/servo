# Increment 144: accessibility aria-description

## Finding

Elements exposed accessible names and role descriptions, but direct `aria-description` text was not serialized. Assistive technology therefore missed supplementary descriptions distinct from names.

## Change

Elements now serialize non-empty `aria-description` values as their AccessKit description, with dynamic mutation support through the existing attribute-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_aria_description` verifies initial serialization and dynamic mutation.

## Remaining gaps

`aria-describedby` reference resolution and native `title`-as-description fallback remain unimplemented; both require distinguishing description use from accessible-name fallback.
