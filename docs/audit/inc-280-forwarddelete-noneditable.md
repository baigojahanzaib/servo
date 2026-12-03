# inc-280: forward-delete non-editable islands

## Measured defect

Collapsed forward delete before a non-editable island leaves the island untouched. Examples from WPT:

- `foo[]<span contenteditable=false>bar</span>baz` should become `foobaz`
- `foo[]<div contenteditable=false>bar</div>baz` should become `foobaz`
- nested non-editable inline islands should be removed atomically

## Diagnosis

The forward-delete traversal descends into non-block children without distinguishing editability. Once inside a non-editable inline island it reaches the inline-node early return, so the island survives. Non-editable descendants of an editable host need atomic treatment here: deletion before the island removes the island rather than entering or partially editing it.

## Implementation under validation

When traversal reaches a non-editable child at the caret side, remove that child atomically and return.

Validation is in progress.


## Validation

Manual exact-commit release probes:

- span island: `foobaz`
- div island: `foobaz`
- nested span island: `foobaz`
- first of two adjacent islands removed, second preserved

Full exact-commit release-build WPT matrix:

| Matrix | Before | After | Change |
| --- | ---: | ---: | --- |
| delete | 7776/7842 | 7776/7842 | exactly unchanged |
| forwarddelete | 7422/7491 | 7429/7491 | 7 fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | exactly unchanged |

All seven fixed assertions are non-editable-island forwarddelete cases; seven exact passing metadata expectations were removed. The remaining nested editing-host placeholder failures are a separate cluster.
