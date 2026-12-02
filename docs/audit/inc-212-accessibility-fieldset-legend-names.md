# Increment 212 — fieldset legend names

`<fieldset>` groups now derive their accessibility name from their direct `<legend>` child's
computed name when no explicit ARIA name overrides it. Resolution happens in the accessibility
tree rather than by snapshotting legend text into layout, so text edits inside the legend update
the legend first and then propagate to the containing group through normal tree damage. This
implements the form-group naming rule without reprocessing unrelated DOM ancestors.
