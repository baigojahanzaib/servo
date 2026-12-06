# Increment 470: select listbox separators

Status: implemented and locally validated; prepared for review.

## Mechanism

Persistent select listboxes mirror direct `<hr>` separator children into the UA row list. The row
gets `role=separator`, a compact horizontal-rule style, no option index and no option state
attributes. It is therefore non-actionable for pointer/keyboard activation while participating in
the visual row order and the exposed accessibility structure.

Visual rows are collected in preorder across valid select contents. Option indices are assigned only
to `<option>` elements, so separators do not disturb the existing light-DOM `list_of_options` indices
used by activation, keyboard navigation, typeahead and scroll-into-view. Positional row reuse is
retained: a row whose kind changes is rewritten in place rather than rebuilding the UA subtree, which
preserves the stable-row ownership behavior established for accessibility mutations.

## Test

`test_accessibility_select_listbox_separator_row` verifies the exposed row order as
`ListBoxOption`, `Splitter` (AccessKit's separator role), `ListBoxOption` for a listbox containing an `<hr>` between two options.

## Deferred

- optgroup label/group rows and hierarchy;
- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- whitespace typeahead interaction once Space selection semantics are defined;
- active descendant/focused-option exposure, if required by platform accessibility clients.
