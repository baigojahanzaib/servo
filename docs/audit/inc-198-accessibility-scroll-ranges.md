# Increment 198 — accessibility scroll ranges

Scrollable accessibility nodes now expose minimum and maximum scroll positions in addition to the
current offset. The layout accessibility tree retains the range calculated by the paint scroll tree
and reuses it for compositor-initiated offset-only updates; layout rebuilds refresh the range, so
content or viewport size changes serialize updated bounds. Root and element scrollers share the same
mechanism.

Verification:

- `test_accessibility_scroll_ranges`: PASS
- `test_accessibility_display_none_change_scroll`: PASS
- `test_accessibility_bounds_updated_after_renderer_scroll`: PASS
- `test_accessibility_bounds_updated_after_script_scroll`: PASS
- `test_accessibility_build_initial_tree_after_scroll`: PASS
