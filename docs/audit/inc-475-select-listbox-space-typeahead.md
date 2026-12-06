# inc-475: select listbox Space typeahead

Date: 2026-12-06

## Mechanism

Whitespace now participates in select-listbox typeahead when a typeahead session
is already active. This allows incremental searches such as `a`, Space, `t` to
match an option label like `a two` after label whitespace normalization.

Space retains its multiple-selection toggle behavior when it starts outside an
active typeahead session. Ctrl/Command+Space also retains the existing explicit
toggle behavior even during a typeahead session; only unmodified Space is
captured as typeahead input. Once the one-second typeahead session expires,
unmodified Space becomes a selection toggle again.

This matches the Chromium behavior described in Chromium issue 473050 / review
1058243002: active typeahead sessions treat Space as part of the search string,
while otherwise preserving Space's control-specific activation behavior.

## Refuted alternative

A plausible-looking follow-up would have made multiple-select typeahead move
keyboard focus without selecting, because newer customizable-select tests use
that focus-only model. Current Chromium `HTMLSelectElement::TypeAheadFind`
refutes that for legacy non-base-select controls: outside customizable select
popup/in-page modes, typeahead still selects the matched option with
`kDeselectOtherOptionsFlag`, including for multiple selects. This increment
therefore changes only whitespace disambiguation and leaves legacy selection
semantics unchanged.

## Coverage

`test_select_multiple_typeahead_includes_spaces` verifies that:

- unmodified Space during an active typeahead session does not toggle off the
  initially selected option;
- `a`, Space, `t` selects `a two`, proving that the space is part of the
  accumulated prefix rather than ignored or treated as a fresh search boundary;
- Ctrl+Space still toggles the focused option even during that active session.

Separate-process regressions pass for existing typeahead navigation,
Ctrl/Command focus movement and Space toggling, Shift range selection, and
unmodified keyboard navigation.

## Deferred

- Ctrl+Shift+Arrow behavior, which is still consumed without changing focus or
  selection.
- Exact platform-native behavior for whether active descendant persists while
  blurred.
