# Increment 201 — native dialog modality

Native `<dialog>` elements now combine `aria-modal` with the live HTML modal state when
serializing AccessKit `Modal`. `showModal()` and `close()` mutate element state rather than
attributes, so modal serialization is refreshed from both DOM damage and layout/state damage;
attribute-only `aria-modal` changes still use the normal node-damage path.

Verification:

- `test_accessibility_native_dialog_modal_state`: PASS
- `test_accessibility_aria_modal_state`: PASS
- `test_accessibility_region_flags`: PASS

Related uncovered gap: explicit `role=dialog` is not currently in the supported ARIA role map,
even though native `<dialog>` maps to `Role::Dialog`. That role-mapping gap is intentionally separate
from this live-state increment.
