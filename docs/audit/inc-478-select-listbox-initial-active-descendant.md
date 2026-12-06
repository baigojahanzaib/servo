# inc-478: select listbox initial active descendant

Date: 2026-12-06

## Mechanism

A never-interacted select listbox now exposes the last selected option as its
active descendant. Explicit keyboard focus still wins once it exists. If no
option is selected, no active descendant is synthesized before interaction;
keyboard navigation/focus initialization can still choose the first enabled
option at that point.

This follows the Chromium `ListBoxSelectType::ActiveSelectionEnd()` shape: an
explicit active selection end wins, otherwise the implementation falls back to
`LastSelectedOption()`. Servo previously had no active descendant before first
focus because its only source was the keyboard-focused-option state. The same
fallback also means initial keyboard navigation starts from the last selected
option rather than the first selected option when several options are selected.

Visual focus-ring behavior is unchanged: the ring appears only for the active
row while the select itself has DOM focus.

## Coverage

`test_accessibility_select_listbox_active_descendant` now uses two selected
options and verifies that the last selected option is active before focus,
that focusing preserves it, that Ctrl+Arrow movement updates it, and that it
persists after blur.

Separate-process regressions pass for multiple-selection Ctrl/Space toggling,
Shift range selection, and ordinary keyboard navigation.
