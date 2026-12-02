# inc-182: native radio-button groups

## Gap

Native `<input type=radio>` controls were exposed as individual `RadioButton` nodes, but AccessKit's
`radio_group` relationship was never populated. Platform assistive technologies therefore could not
determine which native radios mutually exclude one another.

## Implementation

Native radio inputs now contribute a layout-safe grouping key consisting of:

- the non-empty `name` value;
- the opaque identity of the form owner;
- the opaque identity of the containing tree root.

Radios with a missing or empty name are singleton groups, matching HTML's grouping rules. The layout
accessibility tree resolves those keys tree-wide after all node updates, then writes ordered AccessKit
`radio_group` node-ID lists including the node itself.

Tree-wide regrouping is deliberate: changing one radio's `name`, `form`, type, form owner, or position
must update the relationships exposed by every affected member, including members whose own DOM nodes
were not directly mutated.

## Verification

Release accessibility tests on macOS arm64:

- `test_accessibility_native_radio_groups`: PASS — verifies same-form grouping, separation by form
  owner, singleton handling for different/missing names, and dynamic propagation when one radio moves
  into another group.
- `test_accessibility_form_control_roles`: PASS.
- `test_accessibility_form_control_state_and_dynamic_updates`: PASS.
- `test_accessibility_checkbox_indeterminate`: PASS.
- `test_accessibility_selection_roles`: PASS.

## Remaining gaps

- ARIA `role=radio` grouping is separate from native input grouping and still depends on author-supplied
  containment/ownership semantics.
- Shadow-root grouping is keyed by tree-root identity, but there is not yet a dedicated shadow-DOM
  regression fixture.
- Real VoiceOver behavior for group navigation and speech output remains unverified on this VM.
