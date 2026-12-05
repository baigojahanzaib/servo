# inc-457: select listbox rendering architecture

## Finding

The accessibility role distinction landed in inc-455/#986, but visible `<select multiple>` and `<select size=N>` list boxes cannot yet expose meaningful option children because Servo does not render that control shape as a list of options.

Direct code evidence: `HTMLSelectElement`'s UA shadow tree stores only `selected_option: Dom<Text>`. Its construction creates a closed-select box containing one text container and a chevron; `update_shadow_tree` writes either the selected option label or `"N selected"` into that single text node. `display_size()` is used for selection/validation behavior, not to choose a different shadow representation. Light-DOM `<option>` and `<optgroup>` children therefore produce neither rendered rows nor ordinary flat-tree accessibility children. This explains the inc-455 negative result: zero `ListBoxOption` nodes existed beneath listbox-shaped selects.

## Architectural constraint

Do not fix this by synthesizing accessibility-only option nodes divorced from layout. A correct option node needs real geometry, hit testing, visibility, scrolling, keyboard/pointer behavior, selected/disabled state, grouping, and action dispatch. Accessibility-only virtual children would duplicate those mechanics and could not honestly represent the rendered control.

## Recommended mechanism

Implement the listbox rendering shape first, then expose it:

1. Split the select UA shadow representation by control shape. Keep the existing selected-text plus chevron structure for the size-one, non-multiple drop-down shape. Create an option-list structure for `multiple` or valid `size > 1`.
2. Mirror the select's list of options into semantic UA shadow rows: label text, optgroup grouping, selectedness, disabledness, and dynamic mutation updates. Reuse the existing light-DOM list-of-options and displayed-label helpers rather than scraping layout or adding parallel parsing rules.
3. Implement pointer and keyboard interaction on those rows through the normal trusted input pipeline. Option activation must update selectedness, dirtiness, input/change notifications, constraint validation, and the owning select state instead of directly mutating accessibility nodes.
4. Mark only the semantic listbox contents as accessibility-preserving UA widget contents. Keep the closed dropdown internals hidden. The rows can then be serialized with option/list semantics while retaining real geometry and hit targets.
5. Reconcile accessibility ownership after rendering exists. If shadow rows are the rendered objects, they should be the accessible objects; light-DOM options can remain hidden implementation data for the listbox shape, as they already are for the closed select.

## Relation to datalist work

This is distinct from datalist popup ownership. Datalist suggestions are transient embedder/input-control UI, while listbox selects are persistent rendered page controls. They should share option state and naming helpers, but not necessarily share popup or virtual-node machinery.

## Current verified state

- inc-455/#986: listbox-shaped select hosts expose `Role::ListBox` and multiselectable state.
- inc-456/#987: option nodes that are serialized have native labels and label invalidation.
- Missing: the listbox-shaped select's rendered option rows, actions, geometry, grouping, keyboard interaction, and therefore meaningful visible option accessibility children.
