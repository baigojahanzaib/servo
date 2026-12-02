# Increment 192 — accessibility scroll positions

Scroll containers already translated their children's accessibility geometry when script or input
scrolled them, but the scroller itself did not expose its current position. AccessKit `ScrollX` and
`ScrollY` now serialize the latest layout scroll offset whenever a pending scroll update is applied.

`ScrollXMin/Max` and `ScrollYMin/Max` remain future work because layout accessibility currently
receives offsets without the scrollable overflow range needed to compute trustworthy bounds.

Verification:

- `test_accessibility_display_none_change_scroll`: PASS; asserts the scroller update and `(0, 500)`.
- `test_accessibility_bounds_updated_after_renderer_scroll`: PASS
- `test_accessibility_bounds_updated_after_script_scroll`: PASS
