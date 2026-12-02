# Increment 145: accessibility `aria-describedby`

## Finding

Servo serialized direct `aria-description` text but did not resolve `aria-describedby` ID references. Referenced descriptions are the more common authoring pattern because they can reuse visible explanatory text.

## Change

Layout now resolves whitespace-separated `aria-describedby` IDs through the same layout-safe document traversal used for `aria-labelledby`, normalizes the referenced text content, and joins multiple references in author order. Referenced text takes precedence over direct `aria-description`; when the reference attribute is absent or resolves empty, the direct attribute remains the fallback.

Script-side accessibility damage propagation now treats `aria-describedby` like `aria-labelledby`: mutating text inside a referenced element damages every element that references its ID, so live description changes are serialized without waiting for a layout-only change.

## Verification

`test_accessibility_aria_describedby` covers multi-reference ordering/normalization, precedence over `aria-description`, live target-text mutation propagation, and fallback to `aria-description` after removing the reference attribute.

## Remaining gaps

The traversal uses concatenated text content rather than the full accessible-name/description computation for referenced nodes, so it does not yet implement every embedded-control, hidden-reference, or `aria-label` recursion rule from the AccName specification.
