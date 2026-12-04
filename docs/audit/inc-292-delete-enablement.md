# inc-292: delete command enablement and return value

## Evidence

Post-inc-291 delete has two remaining return-value-only failures:

```text
<div><div contenteditable=false><span contenteditable>{}<br></span></div></div></div>
<p>{}<span contenteditable=false>ab</span></p>
```

In both cases compare-innerHTML already passes. Servo returns `false` because its delete-specific enablement logic rejects a collapsed caret when every index along the caret-to-host chain is zero.

Chrome returns `true` for both controls. In the nested inline-host case Chrome also removes the placeholder `<br>`; generated WPT accepts the unchanged form as well, so the measured Servo defect is the return value rather than that optional serialization.

## Diagnosis

The current execCommand specification does not define a positional delete enablement exception. Non-miscellaneous commands are enabled when the active range endpoints are editable or editing hosts in a shared editing host. Servo's additional caret-position check is therefore nonstandard. It also predates the editing command implementation's current scan-boundary behavior: delete already returns true for an in-host no-op scan once execution is reached.

Removing the nonstandard positional check makes more no-op delete executions reachable. That exposes a second spec mismatch in the shared dispatcher: it fired `input` whenever the command action returned true, even when the action made no DOM mutation. Chrome returns true without firing `input` for no-op backward deletion at a host start or before a non-editable island. A generation-based gate using `editing_measurement_mutations` was tested and rejected: that generation advances for layout/style invalidation as well as real DOM mutation, so it fired `input` even for a mutation-free host-start backward delete. Correct input-event gating needs command/action-level mutation reporting or a mutation-specific counter; that is a follow-up correctness issue, not required for the two measured WPT return-value assertions.

## Validation

Exact release-build manual probes return true for both target inputs. Full real-WPT matrix comparison against inc-291:

- delete: 7822/7842 -> 7824/7842, exactly the two target return-value assertions fixed, zero regressions.
- forwarddelete: 7471/7491 unchanged.
- insertText: 3008/3009 unchanged.

Only the two exact passing delete metadata entries were pruned. The input-event no-op mismatch remains open and is deliberately not hidden by this change.
