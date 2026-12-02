# Increment 170: list, tree, menu roles and mapping cleanup

## Finding

Several structural container/item roles were still filtered out even though selection, checked, expanded, level, and set-position state serialization now exists. The earlier basic-table change also duplicated existing native table entries in the host-element role map; duplicates were harmless because the values were identical, but they made the mapping misleading.

## Change

Duplicate native table entries are removed. ARIA `group`, `listitem`, `menu`, `menubar`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `radiogroup`, `separator`, `tree`, and `treeitem` now map to their AccessKit roles.

## Verification

`test_accessibility_list_tree_and_menu_roles` covers tree/treeitem, menu/menuitemcheckbox checked state, and radiogroup exposure.

## Remaining gaps

Name-from-content is still limited and does not yet implement the full ARIA accessible-name algorithm for these item roles. Required-child/ownership validation, menu keyboard interaction, tree hierarchy behavior, and native radio grouping remain unimplemented.
