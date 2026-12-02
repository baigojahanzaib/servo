# Increment 196 — native tooltip metadata

HTML `title` metadata now serializes as AccessKit `Tooltip`, including mutation/removal. The title
fallback was removed from the primary accessibility label because AccessKit explicitly requires a
node whose only name comes from a tooltip to expose that text through `tooltip` rather than
`label`. Platform adapters can then decide whether and how to present tooltip fallback names.

`placeholder` remains a text-control naming fallback because it is control-specific labeling
metadata rather than tooltip metadata.

Verification:

- `test_accessibility_form_control_placeholder_title_names`: PASS
- `test_accessibility_form_control_accessible_names`: PASS
- `test_accessibility_accesskey`: PASS
