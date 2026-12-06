# inc-479: select listbox option positions

Date: 2026-12-06

## Mechanism

Listbox option group-position metadata is now inferred in the retained
accessibility tree. Exposed `ListBoxOption` nodes are grouped by their nearest
`ListBox` ancestor in tree order, including options nested inside optgroup
`Group` nodes. Each option without explicit `aria-posinset` receives zero-based
AccessKit `position_in_set`; the listbox receives the complete option count as
`size_of_set` unless explicit `aria-setsize` propagation already supplied one.

Group labels and separator rows do not consume positions because they are not
`ListBoxOption` nodes. Positions therefore describe the logical option list
rather than the visual row list, matching the way native select options are
numbered across optgroups. Mutating the option structure recomputes both the
positions and listbox size.

## Coverage

`test_accessibility_select_listbox_option_positions` verifies positions across
a direct option, two grouped options, a separator boundary, and a following
direct option. It also verifies that appending an option updates the inferred
set size and trailing position.

## Deferred

- Platform adapter verification of how inferred listbox set metadata is
  surfaced to AT-SPI and macOS accessibility clients.
- `aria-owns`-based listbox ownership is not part of the inference; the
  mechanism uses the serialized containment hierarchy.
