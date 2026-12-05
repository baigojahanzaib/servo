# inc-455: select listbox semantics

## Outcome

`<select>` now follows HTML-AAM's two native control shapes in the accessibility tree:

- `multiple` or a valid `size` greater than 1 serializes as `Role::ListBox`.
- the single-select, size-one shape remains `Role::ComboBox` with implicit `HasPopup::Listbox`.
- a native `multiple` select exposes multiselectable state even without explicit `aria-multiselectable`.
- live `multiple` and `size` mutations recompute the role and multiselectable state through existing attribute damage.

## Validation

`cargo test -p servo --test accessibility test_accessibility_select_listbox_semantics --release -- --exact --nocapture`

passes on macOS arm64. The regression coverage includes a multiple select, a size-two select, removal of `multiple` back to combobox shape, and adding `size=2` back to listbox shape.

## Evidence and limitation

The first version of the regression also asserted that four visible light-DOM `<option>` children would be serialized as listbox options. It failed with zero options in the accessibility tree. That is not a role-mapping failure in the option helper: select rendering uses a UA shadow representation and the light-DOM options do not produce ordinary layout/accessibility nodes, including in the listbox shapes.

Therefore this patch corrects the control role and state, but visible select option serialization/actions remain an unresolved architecture gap. A complete Chromium-aligned listbox will need mechanism-level synthetic or shadow-tree accessibility exposure for rendered options, including names, selectedness, disabledness, grouping, focus/active descendant behavior, and mutation invalidation.
