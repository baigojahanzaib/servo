# Increment 193 — list marker accessibility styles

List items now expose their computed CSS marker style through AccessKit `ListStyle`. Image markers
map to `Image`; disc/circle/square and decimal markers map to their concrete styles; other ordered
or language-specific counter styles conservatively map to `Other`. `list-style-type: none` omits
the property. Dynamic style mutations update the value.

Verification:

- `test_accessibility_list_item_marker_style`: PASS
- `test_accessibility_list_tree_and_menu_roles`: PASS
