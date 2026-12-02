# Increment 147: generic ARIA accessible names

## Finding

Explicit `aria-label` and `aria-labelledby` names were serialized for form controls and images, but ordinary elements ignored them. Generic elements instead always derived their label from descendant text, so an author-provided ARIA name could not override content and removing that override did not reliably restore name-from-content.

## Change

Accessibility nodes now track whether their accessible name comes from an explicit/attribute-backed source. Generic elements serialize `aria-labelledby`/`aria-label` through the existing layout-safe accessible-name resolver. When the explicit name is removed, name computation falls back to descendant text and recomputes it even if the subtree itself did not change.

## Verification

`test_accessibility_generic_aria_names` covers explicit-name precedence over visible text and restoration of name-from-content after removing `aria-label`.

## Remaining gaps

This is still not the full AccName algorithm: embedded controls, hidden referenced content, `aria-label` recursion rules, `title` fallback for non-controls, and host-specific name prohibited/required validation remain incomplete.
