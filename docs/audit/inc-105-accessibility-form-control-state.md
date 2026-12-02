# Increment 105: accessibility form-control state

## Scope

Expose the state assistive technology needs for the form-control roles added in increment 104: labels, placeholders, live text values, checkbox/radio checkedness, disabled, required, and readonly.

## Root causes found

1. `HTMLInputElement` and `HTMLTextAreaElement` keep their live text in script-side `TextInput` state. The static `value` attribute is not updated when users type or script assigns `.value`, so serializing only attributes exposes stale text.
2. Checkbox/radio checkedness is script-internal `Cell<bool>` state, not an attribute after dynamic updates.
3. Newly serialized form-control labels were immediately cleared by the accessibility tree's descendant-name recomputation. That recomputation runs on role/subtree changes and is appropriate for name-from-content roles such as links and headings, but form controls use explicit names rather than descendant text.
4. Live control mutations updated layout/shadow content but did not record accessibility node damage, so accessibility-only state changes could be missed.

## Implementation

- Added layout-safe accessors on `ServoLayoutElement` for text-control values and input checkedness. These read script state only through the existing unsafe layout snapshot boundary.
- Serialized form-control `aria-label`, `placeholder`, live value, `Toggled`, disabled, required, and readonly into AccessKit nodes.
- Prevented descendant-name recomputation from clearing labels on DOM form controls (`input`, `textarea`, `select`); descendant naming still applies to ordinary name-from-content elements.
- Recorded accessibility node damage when input/textarea text changes, input values change, or checkedness changes. The existing damage path wakes rendering, so these mutations reach assistive technology without relying on unrelated layout damage.

## Verification

Release build, Apple Software Renderer:

```text
cargo test -p servo --test accessibility test_accessibility_form_control_state_and_dynamic_updates --release
1 passed

cargo test -p servo --test accessibility test_accessibility_form_control_roles --release
1 passed

cargo test -p servo --test accessibility test_accessibility_link_href_mutation_updates_click_action --release
1 passed

cargo test -p servo --test accessibility test_accessibility_clickable_roles_and_actions --release
1 passed
```

The state test verifies initial label/placeholder/required/readonly/disabled state, checkbox `Toggled::True`, textarea value, then script-assigned input/textarea values and checkbox `Toggled::False` in a subsequent accessibility tree update.

## Remaining gaps

- Full accessible-name computation: associated `<label for>` elements, implicit wrapping labels, `aria-labelledby`, and most ARIA naming precedence.
- Nontextual input values (range, number, date/time, color) and their min/max/step/orientation metadata.
- `select` option/listbox structure and selected-option state.
- Text-selection ranges, editing actions, insertion-point metadata, and platform-native editing behavior.
- Placeholder visibility through `accesskit_consumer::NodeRef::placeholder()` is affected by hidden placeholder shadow text being counted as a text run; the test asserts the serialized AccessKit placeholder property directly.
