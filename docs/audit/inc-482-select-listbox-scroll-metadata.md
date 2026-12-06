# inc-482: select listbox scroll metadata

Date: 2026-12-06

## Concrete defect

After inc-481 retained the transparent UA-shadow scroll container, option row
geometry updated correctly, but platform-facing listbox state still did not
describe the scroll viewport. The serialized scroll offsets and ranges lived on
the transparent container, which consumers filter out, while the visible
listbox host neither exposed scroll metadata nor reported that it clipped its
children. Since transparent containers are skipped when consumers resolve the
filtered parent, offscreen rows could remain visible to platform accessibility
clients instead of being treated as clipped by the listbox viewport.

## Mechanism

Native listbox selects now report `clips_children` even though the physical
overflow container is a private UA-shadow child. Scroll-only updates still
apply transforms to the transparent scroll container's children, and also
mirror scroll position and range metadata onto the containing native listbox
host when that container is its direct accessibility child. The mirror copies
metadata only; it does not reapply the scroll transform a second time.

This keeps widget-internal structure hidden while exposing the logical native
control state that Chromium-style listbox accessibility clients expect.

## Coverage

`test_accessibility_select_listbox_scroll_bounds` now additionally verifies
that the listbox host exposes clipping, positive vertical scroll position after
End-key scrolling, and a coherent maximum scroll range. It also verifies that
the clipped first option is excluded by AccessKit's common consumer filter
while the visible final option remains included. Dynamic removal of the
listbox-producing `multiple` and `size` attributes transitions the host back to
a combobox and clears its stale scroll metadata and clipping state.
