# Inc 179 — Select values serialized from light-DOM options

## Problem

After user-agent shadow internals were hidden from accessibility, `<select>` still needed a temporary exception because its combobox value was scraped from the private shadow text node. That exposed implementation details and made the value depend on shadow-tree serialization rather than the semantic light-DOM options.

## Change

- Serialize the combobox value directly from the select's light-DOM list of options.
- Follow the existing select behavior: use the selected option's non-empty `label` attribute or text, collapse whitespace, and use `"N selected"` for zero or multiple selected options.
- Exclude nested select/option/hr/datalist subtrees and nested optgroups according to the existing list-of-options rules.
- Expose option selectedness through a layout-safe getter.
- When the select's displayed value changes, mark the host select with accessibility node damage so live selection and label mutations reach assistive technology.
- Remove the temporary select exception from user-agent shadow preservation, leaving select internals hidden like other native widget internals.
- Remove descendant-text scraping for combobox values; native selects now use the host-level mechanism instead.

## Verification

Release-mode accessibility tests passed individually on macOS arm64:

- `test_accessibility_select_value_and_mutation` — initial value, `selectedIndex` mutation, dynamic option `label` mutation, and zero exposed select children.
- `test_accessibility_select_option_value_sources` — optgroup traversal, non-empty `label` precedence, whitespace collapsing including newline whitespace, multiple-select `"2 selected"`, and zero exposed select children.
- `test_accessibility_text_input_selection`
- `test_accessibility_form_control_roles`
- `test_accessibility_numeric_and_nontext_input_values`
- `test_accessibility_range_widget_values`

The release test builds compiled the affected `servo`, `servo-layout`, and `servo-script` crates successfully.

## Remaining gaps

- Text edits inside an existing option text node only update accessibility when Servo's existing select shadow-update path runs; character-data-only select invalidation remains a broader form-control gap.
- `<option>`/`<optgroup>` are still not exposed as a native listbox/tree structure; this increment only removes private shadow internals from the combobox representation.
- Real VoiceOver validation is still missing on this VM.
