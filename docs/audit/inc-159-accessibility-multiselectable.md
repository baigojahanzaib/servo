# Increment 159: `aria-multiselectable`

## Finding

Servo mapped selection roles but omitted `aria-multiselectable`, so listboxes could not expose whether multiple options may be selected.

## Change

Elements now serialize explicit true `aria-multiselectable` into AccessKit multi-selectable state, and false or absent values clear it. Dynamic mutations use the existing attribute damage path.

## Verification

`test_accessibility_aria_multiselectable` covers initial serialization and dynamic removal of multi-selectability.

## Remaining gaps

This does not enforce role-specific validity or implement selection ownership/focus behavior.
