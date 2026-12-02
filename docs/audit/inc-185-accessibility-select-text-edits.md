# inc-185: select values after descendant text edits

## Gap

A selected `<option>` label can be assembled from descendant text. Structural child mutations refreshed
the select shadow text, but editing an existing text node below the option did not reach the option when
the text was nested inside another element. Accessibility therefore kept exposing the stale combobox value.

## Implementation

Character-data edits now offer an opt-in `descendant_text_changed` virtual hook to ancestors after the
normal direct-parent `children_changed` dispatch. `<option>` implements that hook to refresh its owning
select's displayed label when the option is selected and has no overriding `label` attribute. Direct child
edits still use the existing `children_changed` path, so they are not handled twice.

## Verification

Release accessibility tests on macOS arm64:

- `test_accessibility_select_nested_text_mutation`: PASS — nested and direct character-data edits update
  the exposed select value.
- `test_accessibility_select_value_and_mutation`: PASS.
- `test_accessibility_select_option_value_sources`: PASS.
- `test_accessibility_form_control_state_and_dynamic_updates`: PASS.

## Remaining gaps

`<option>`/`<optgroup>` native listbox structure and real VoiceOver validation remain unimplemented.
