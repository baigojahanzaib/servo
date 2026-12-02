# Increment 113: `aria-labelledby` dependent mutations

## Finding

Accessible names can be computed from separate elements referenced by `aria-labelledby`. Servo already serialized those names for form controls and images, but mutating text inside the referenced element only damaged the referenced subtree. The dependent control or image could keep the old name in the platform accessibility tree.

## Change

When accessibility damage occurs, the script thread now collects IDs on the damaged node's inclusive ancestors and scans the document for elements whose `aria-labelledby` token list references one of those IDs. Matching dependents receive node-level accessibility damage directly. The original mutation still performs the normal rendering wake; dependent damage is added to the same pending update instead of recursively entering the damage path.

The lookup intentionally mirrors the document-wide lookup used by layout serialization. It applies to any element using `aria-labelledby`, not only form controls, so image names and future role implementations use the same propagation mechanism.

## Verification

Release build on macOS arm64:

- `test_accessibility_aria_labelledby_target_mutation_updates_dependents` passes. It covers both an input and an image whose shared `aria-labelledby` target text changes.
- Regression tests pass: label-text mutation, image alt mutation, form-control accessible names, and empty-alt presentational behavior.

## Remaining gaps

- Removing or changing a referenced element's `id` does not yet find dependents of the old ID, because attribute mutation handling does not propagate the old value into this path.
- Structural insertion/removal of `aria-labelledby` target elements can require broader dependent invalidation.
- The reverse lookup is a document scan. This matches the current label lookup strategy, but a maintained reverse dependency map would be more efficient on very large documents.
- Recursive `aria-labelledby` references, cycle handling, visibility rules, and the full accessible-name computation remain incomplete.
