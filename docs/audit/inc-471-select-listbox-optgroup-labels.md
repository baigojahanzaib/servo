# Increment 471: select listbox optgroup labels

Status: implemented and locally compile/regression validated; prepared for review.

## Mechanism

Persistent listboxes mirror valid `<optgroup>` children as bold non-semantic label rows before their
options. Group labels have no option index, state attributes or semantic role: they are visual grouping
chrome for now, are not activation targets, and do not alter light-DOM option indices used by pointer,
keyboard, typeahead or scrolling. Positional rows are rewritten in place when kinds change.

## Test

Existing keyboard-navigation regression compiles and passes. Dedicated visual/hierarchy coverage is
still needed because closed UA shadow rows are not script-introspectable.

## Deferred

- nested accessibility `group` hierarchy rather than visual-only labels;
- option indentation and platform-faithful group label styling;
- multiple-selection keyboard semantics and active descendant state.
