# Increment 200 — accessibility child clipping

Element accessibility nodes now expose AccessKit `ClipsChildren` when either computed overflow axis
is not `visible`. This includes `hidden`, `clip`, `scroll`, and `auto`, all of which prevent some
child content from being freely visible outside the element box. Dynamic overflow mutations update
the flag through normal style/layout damage.

Verification:

- `test_accessibility_clips_children`: PASS
- `test_accessibility_display_none_change_scroll`: PASS
- `test_accessibility_font_attributes`: PASS
