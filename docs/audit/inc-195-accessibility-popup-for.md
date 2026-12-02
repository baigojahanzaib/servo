# Increment 195 — reverse popup relationships

Elements referenced through `aria-controls` by a source with a matching `aria-haspopup` type now
expose AccessKit `PopupFor` back to the controlling source. This gives assistive technologies the
reverse edge needed to move from a menu/listbox/tree/grid/dialog back to its control without
scanning the tree. The reverse edge is recomputed tree-wide after relationship resolution, so late
target insertion, source removal, and type changes cannot leave stale links. Only `aria-controls`
is used for the reverse edge; `aria-owns` can imply ownership but is not by itself popup
invocation metadata.

Verification:

- `test_accessibility_popup_for_reverse_relationship`: PASS
- `test_accessibility_aria_controls_relationship`: PASS
- `test_accessibility_aria_haspopup`: PASS
