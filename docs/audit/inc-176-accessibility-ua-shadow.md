# Increment 176: user-agent shadow encapsulation

## Finding

Native widget shadow internals leaked into the accessibility tree as generic containers. For example, `progress` and `meter` exposed their private implementation `<div>` children beneath the semantic control even though assistive technology should only see the host widget and its serialized value.

## Change

Accessibility child construction now filters nodes marked as belonging to user-agent widget shadow trees. The host element remains exposed; only private UA shadow internals are hidden. Text-input widgets intentionally retain their internal editable text runs because AccessKit text positions and selections require them. Selects temporarily retain their shadow contents because the current combobox value mechanism derives the displayed value from that text; replacing that with direct selected-option serialization is a follow-up. Light-DOM children are unaffected; children assigned through slots in user-agent shadow trees are preserved while the private slot nodes themselves are hidden.

## Verification

`test_accessibility_range_widget_values` now asserts that native `progress` and `meter` expose no children while retaining their semantic roles and numeric values. Release regressions pass for text-input selection, form-control roles/names/values, and select value mutation.

## Remaining gaps

Select `<option>`/`<optgroup>` structure still needs deliberate native-listbox semantics rather than accidental flat-tree exposure. User-agent media controls, if added, need their own accessibility design rather than raw shadow-node exposure. This filtering does not hide author shadow trees, which are part of the accessible DOM.
