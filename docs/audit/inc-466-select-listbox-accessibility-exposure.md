# Increment 466: select listbox accessibility exposure

Status: implemented and locally validated; opened for review.

## Mechanism

Native persistent-listbox rows are now exposed in the accessibility tree as children of the select
host. The mechanism is deliberately not a host-wide “preserve all UA contents” switch:

- `ServoLayoutNode::is_in_semantic_ua_widget` still honors text-control hosts whose complete UA
  contents are needed for editable text serialization.
- In addition, a UA-shadow node is semantic when it or one of its shadow-tree ancestors has an
  explicit `role`. The role marks intentional semantic widget chrome; descendants are included so
  row text runs can carry the option name.
- Accessibility flat-tree collection recursively passes through anonymous private UA-shadow
  elements without exposing those containers. Intentionally semantic descendants are therefore
  flattened directly under the host control instead of exposing private wrapper structure.

For the select listbox this yields host `ListBox` → row `ListBoxOption` → row text `TextRun`. The
anonymous listbox container, dropdown chrome and chevron remain private. Existing row `role=option`,
`aria-selected` and `aria-disabled` mutations provide role and state serialization without
duplicating state in the host.

## Regression coverage

`test_accessibility_select_listbox_semantics` now asserts exposed row roles, labels, selected
state, disabled state and text-run contents.

`test_accessibility_select_listbox_option_row_mutations` verifies live selectedness updates,
option removal, option insertion and removal of every row when the control leaves listbox mode.
This is the important ownership/rooting case: removal must not trigger `Node removed from
accessibility tree wasn't rooted`.

`test_accessibility_select_listbox_option_click_action` verifies that enabled rows support the
AccessKit click action, disabled rows do not, and forwarding click activation to an enabled row
selects the corresponding light-DOM option through the normal trusted click activation path.

Focused neighboring regressions passed for native text semantics, text-input selection, native
input click actions and datalist combobox semantics.

## Notes

The earlier rooting assertion is not fixed by special removal logic. The likely structural problem
was exposing semantic rows while still treating their private ancestors as accessibility children
or deleting/recreating rows wholesale. Stable positional rows plus flattening through anonymous
containers produce a host-owned tree shape that the existing removal reconciliation handles. If
future mutations reintroduce the assertion, instrument the exact removed opaque node and its
accessibility parent rather than hiding rows again.

## Deferred

- active descendant/focused-option state and keyboard focus synchronization;
- non-click option actions or richer selection actions if platform ATs require them;
- optgroup and separator rows;
- ensuring row scroll positions and bounds remain correct inside a scrolled listbox;
- open datalist suggestion popup ownership.
