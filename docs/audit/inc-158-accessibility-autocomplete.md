# Increment 158: `aria-autocomplete`

## Finding

Servo omitted `aria-autocomplete`, so text-entry controls could not expose inline, list, or combined autocomplete behavior.

## Change

Elements now serialize valid `aria-autocomplete` values into AccessKit autocomplete state. `none`, empty, absent, and unknown values expose no state. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_autocomplete` covers initial combined autocomplete serialization and dynamic mutation to list behavior.

## Remaining gaps

This exposes author-declared behavior only; combobox popup/list relationships and native input datalist integration remain incomplete.
