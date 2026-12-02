# Increment 149: checkbox indeterminate accessibility state

## Finding

Native checkboxes exposed only boolean checkedness. The platform `input.indeterminate` mixed state was invisible to assistive technology, and mutating it did not wake accessibility serialization.

## Change

Layout can now read input indeterminateness through the layout-safe DOM snapshot. Checkboxes serialize `Toggled::Mixed` while indeterminate, otherwise retaining checked/unchecked state. The `indeterminate` IDL setter now emits control-state accessibility damage and wakes rendering, matching other live control-state mutations.

## Verification

`test_accessibility_checkbox_indeterminate` covers initial unchecked state, mutation to mixed, and mutation back to unchecked.

## Remaining gaps

Radio-group indeterminate visual state is not exposed as mixed because ARIA radios have no mixed checked state. Indeterminate state does not yet affect `aria-checked` bookkeeping beyond the native precedence already used for inputs.
