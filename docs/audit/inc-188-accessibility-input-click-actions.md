# Increment 188 — native input click actions

Interactive ARIA roles already exposed AccessKit `Click` support, but native `<input>` buttons,
checkboxes, and radios did not because click-action detection only special-cased `<button>` and
links. Assistive technology therefore could not tell that these native controls were activatable.

## Mechanism

Native input activation support is now derived from the input type. Button-like inputs
(`button`, `submit`, `reset`, `image`, `file`) plus checkboxes and radios expose `Click` when not
disabled; text-like inputs remain non-clickable through this action because their primary assistive
interaction is text editing. Dynamic `disabled` removal updates the exposed action.

## Verification

- `test_accessibility_native_input_click_actions`: PASS
- `test_accessibility_form_control_roles`: PASS
- `test_accessibility_interactive_aria_roles`: PASS

## Remaining gaps

- Exposing an action is only part of activation; end-to-end platform action dispatch still depends
  on the embedder/adapter path.
- Other inputs with platform pickers or activation behavior (date/time/color/select-like controls)
  need type-specific semantic decisions rather than broad click exposure.
