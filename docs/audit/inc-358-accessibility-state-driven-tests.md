# Increment 358: state-driven accessibility mutation tests

## Finding

`test_accessibility_select_nested_text_mutation` was not failing because select text failed to update. The accessibility pipeline already delivered the corrected combo-box value. The test consumed a queued pre-mutation `TreeUpdate` as the first update after evaluating JavaScript, asserted too early, and then teardown processed the later update containing the corrected value.

Counting updates is therefore insufficient when a mutation races unrelated or already queued accessibility updates. A mutation test must wait until the observed tree reaches the state it is testing, applying every queued update while it waits.

## Change

Added `update_tree_until`, a test helper which drains and applies accessibility updates until a caller-provided tree-state predicate holds. The nested select text mutation test now waits for the actual `"One updated"` and `"Zero updated"` values instead of assuming that the next update is the mutation update.

## Validation

On the Linux development VM, `test_accessibility_select_nested_text_mutation` passed individually in about 0.23 seconds. No native macOS validation is claimed.
