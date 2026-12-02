# Increment 148: interactive ARIA roles

## Finding

The ARIA role safe-list omitted even the most common interactive roles, so `role=button`, `checkbox`, `radio`, and `switch` collapsed to generic containers regardless of the states serialized in earlier increments.

## Change

Those four roles now map to their AccessKit counterparts. They expose click activation unless `aria-disabled=true`; native buttons now honor `aria-disabled=true` for click-action exposure as well. Explicit ARIA names come from the generic accessible-name increment, while checked/pressed state comes from the toggle-state increment.

## Verification

`test_accessibility_interactive_aria_roles` covers role mapping, explicit names, mixed/true toggle state, and click-action support for all four roles.

## Remaining gaps

Keyboard interaction is still the author's responsibility as it is in ARIA generally: Servo does not synthesize space/enter behavior for custom controls. Focusability/`tabindex` exposure, `aria-selected`, tabs/options/listboxes, and full required-state validation remain follow-ups.
