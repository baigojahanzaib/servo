# Increment 151: selection roles and `aria-selected`

## Finding

Servo did not serialize `aria-selected`, and the role safe-list omitted the common tab/listbox widget roles that use it.

## Change

`aria-selected` now maps to AccessKit's optional selected state. `tab`, `tablist`, `tabpanel`, `listbox`, and `option` map to their AccessKit roles; tabs and options expose click activation unless `aria-disabled=true`.

## Verification

`test_accessibility_selection_roles` covers tab/option role mapping, false and true selection state, click-action support, and dynamic tab selection mutation.

## Remaining gaps

`aria-controls`/active-descendant relationships, keyboard focus modeling, roving tabindex, orientation defaults for tab lists, and ownership/required-child validation remain unimplemented.
