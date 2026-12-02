# Increment 126: accessibility text-run bounds

## Finding

Static text was exposed to accessibility without bounds. Text nodes do not own box fragments: their fragments live inside the inline formatting context fragment tree, so the existing node-to-fragment query always returned no geometry. On macOS this prevents assistive technology from reliably mapping static text, carets, or hit-target geometry back to screen positions.

## Change

Text-node box-area queries now walk the fragment tree and union the rectangles of `Fragment::Text` fragments tagged with the originating DOM text node. Accessibility serialization uses those bounds for visible static text, including user-agent text when it has fragments. Empty text without fragments still has no bounds.

## Verification

Release build on macOS arm64:

- `test_accessibility_text_run_bounds` passes and verifies nonempty static-text bounds inside the containing heading.
- `test_accessibility_wrapped_text_run_bounds_union` passes and verifies that text split across line fragments exposes a union spanning multiple lines.
- Regression tests pass for existing element bounds and text-control selection exposure.

## Remaining gaps

- Per-character positions and widths are still not exposed; AccessKit magnifier/caret-range geometry remains incomplete.
- CSS transforms are still not included in accessibility geometry.
- `display: contents` elements still lack union bounds.
