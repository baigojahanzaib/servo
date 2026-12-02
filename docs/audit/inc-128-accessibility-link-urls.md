# Increment 128: accessibility link URLs

## Finding

Links exposed role, name, geometry, and press activation, but not their target URL. accesskit_macOS can expose AccessKit `url` as `NSAccessibilityURLAttribute`, so macOS clients were missing useful destination information.

## Change

Hyperlink elements now serialize their resolved `href` target into AccessKit `url`. Missing or invalid `href` values clear the property. Resolution uses the document base URL and covers dynamic `href` mutations through the existing accessibility attribute-damage path.

## Verification

Release build on macOS arm64: `test_accessibility_link_url` passes for initial absolute URLs and dynamic mutation. Regression-tested link activation.

## Remaining gaps

- `area` shares the serialization path but remains geometrically incomplete because image-map geometry is not represented.
- Per-character text-range geometry, tab/option selection structure, and full ARIA name computation remain open.
