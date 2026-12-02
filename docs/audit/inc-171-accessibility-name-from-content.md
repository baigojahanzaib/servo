# Increment 171: widget names from contents

## Finding

Servo only computed descendant-content accessible names for buttons, headings, and links. ARIA also defines name-from-content for table cells/rows/headers, checkboxes, radio buttons, switches, options, menu items, tabs, and tree items, so those widgets could expose structure without their visible text as the accessible name.

## Change

The name-from-content role set now follows the confirmed ARIA role characteristics for cell/gridcell, row, row/column headers, checkbox/radio/switch, option, menu item roles, tab, treeitem, button/default button, link, and heading. Existing descendant traversal, hidden-subtree exclusion, explicit-name precedence, and mutation propagation are reused.

## Verification

`test_accessibility_widget_names_from_contents` covers menuitem, treeitem, native table cell names, and a dynamic text mutation updating the menu item name.

## Remaining gaps

This is still not the full AccName algorithm: embedded controls, referenced hidden content, pseudo-element markers, recursion rules, and host-specific behavior remain incomplete. List/listitem and group intentionally remain author-named rather than name-from-content per the current ARIA role characteristics.
