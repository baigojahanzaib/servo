# Increment 106: accessibility form-control names

## Scope

Expose form-control accessible names from the three most common naming mechanisms: `aria-labelledby`, `aria-label`, explicit `<label for>`, and implicit wrapping `<label>` elements.

## Implementation

- Added layout-side accessible-name resolution behind `ServoLayoutElement::accessibility_name()`. The implementation uses Servo's existing `LayoutDom` snapshot accessors rather than unsafe parent traversal in the `layout` crate.
- Name precedence is `aria-labelledby`, then `aria-label`, then associated label elements. Text content is whitespace-normalized.
- Explicit labels are found in document order by matching `for` to the control's `id`; implicit labels are found by walking the control's DOM ancestors.
- Accessibility damage inside a label now also damages the label's control directly in script. This avoids recursive damage when the control is itself inside an implicit label, and allows label text mutations to reserialize the control's name.

## Verification

Release build, Apple Software Renderer:

```text
test_accessibility_form_control_accessible_names: passed
test_accessibility_label_text_mutation_updates_control_name: passed
test_accessibility_form_control_state_and_dynamic_updates: passed
test_accessibility_link_href_mutation_updates_click_action: passed
```

The static test covers explicit labels, implicit labels, and `aria-labelledby` precedence over `aria-label`. The dynamic test changes label text with `textContent` and verifies the input's accessibility name in the next tree update.

## Remaining gaps

- Dynamic text mutations inside arbitrary `aria-labelledby` target elements do not yet propagate damage to controls that reference them.
- Changing a label's `for` attribute damages the newly associated control; the previously associated control can remain stale until it receives unrelated damage.
- Label insertion/removal and some structural moves need additional damage propagation.
- The full accessible-name algorithm is still incomplete: `title`, placeholder fallback, embedded-control text exclusion, visibility rules, recursive `aria-labelledby` cycle handling, and naming for non-form-control roles.
