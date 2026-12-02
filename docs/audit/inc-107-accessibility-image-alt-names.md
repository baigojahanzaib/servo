# Increment 107: accessibility image alt names

## Scope

Expose image alternative text as the image accessible name. The structural `img -> Role::Image` mapping was already present after the role-mapping breadth increment; this increment fills the missing name serialization.

## Implementation

- `img` nodes serialize `aria-label` when present, otherwise `alt`, into the AccessKit label.
- Images are excluded from descendant-name recomputation, like form controls, because images are not name-from-content elements. Without this, initial role serialization immediately cleared the alt-derived label.
- Dynamic `alt`/`aria-label` attribute mutations use the existing generalized attribute-damage path and reserialize the image name.

## Verification

Release build, Apple Software Renderer:

```text
test_accessibility_image_alt_name_and_mutation: passed
```

The test verifies the initial alt-derived name and a subsequent `setAttribute('alt', ...)` tree update.

## Remaining gaps

- `aria-labelledby` is not yet included in image naming precedence.
- Empty `alt=""` should be treated as presentational/ignored rather than merely unnamed.
- Images whose accessible name should come from `title` or host-language fallback rules are incomplete.
- Static paragraph text remains architecturally limited by the current `TextRun`/no-text-range model.
