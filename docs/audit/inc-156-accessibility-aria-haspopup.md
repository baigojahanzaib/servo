# Increment 156: `aria-haspopup`

## Finding

Servo omitted `aria-haspopup`, so menu buttons and combobox-like controls could not expose the type of popup they open.

## Change

Elements now serialize AccessKit popup types for menu, listbox, tree, grid, and dialog values. ARIA `true` maps to menu; false, empty, absent, and unknown values expose no popup type. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_haspopup` covers true-as-menu, dialog, and dynamic mutation to listbox.

## Remaining gaps

Native combobox popup semantics are still incomplete because combobox/textbox structure is not yet fully mapped.
