# Increment 472: select listbox optgroup accessibility hierarchy

Status: implemented and locally validated; prepared for review.

## Mechanism

Listbox optgroups are now real nested UA-shadow structure rather than flat visual-only label rows.
Each optgroup becomes a `display: contents` group container with `role=group` and its label as the
accessible name. The visible label row remains inside that container as presentational, aria-hidden
chrome; option rows are descendants of the group. Visual layout therefore stays flat while the
serialized accessibility shape becomes `ListBox` → `Group` → `ListBoxOption` → `TextRun`.

Grouped option rows retain their light-DOM option indices and receive left indentation. Because rows
are now nested, scroll-into-view lookup traverses the whole UA row subtree rather than only direct
listbox-container children. The existing keyboard-scroll screenshot test now places its overflowing
options inside an optgroup and verifies that End scrolls the nested final row into view.

Reconciliation is recursive and positional. Stable unchanged group containers, label rows, option
rows and separators keep their object identity. A node is cleared only when it changes between group
container and leaf-row kinds; option/separator/label state and text are otherwise rewritten in place.
This preserves the accessibility ownership behavior needed by live mutation updates without
misidentifying nested rows as implementation details.

Optgroup label, disabled-state and child mutations now refresh the owning select's shadow tree. The
mutation test covers label changes, option insertion and group removal.

## Tests

- `test_accessibility_select_listbox_optgroup_hierarchy`: verifies one filtered `Group` child with
  the optgroup label and two nested `ListBoxOption` children.
- `test_accessibility_select_listbox_optgroup_mutations`: verifies live label, insertion and removal
  updates.
- `test_select_listbox_keyboard_scrolls_selection_into_view`: now verifies nested grouped rows scroll
  into view.
- Focused regressions passed for ungrouped semantics, option row mutations, separators, pointer row
  activation, keyboard navigation and typeahead.

## Deferred

- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- whitespace typeahead interaction once Space selection semantics are defined;
- active descendant/focused-option exposure, if required by platform accessibility clients;
- platform-faithful fine tuning of group indentation and label styling.
