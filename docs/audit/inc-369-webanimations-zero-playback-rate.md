# inc-369: Web Animations zero playback rate audit

## Status

Fixed on Linux for the validated running-animation cases. Zero playback rate
now preserves script time and freezes rendered progress while the play state
remains running; returning to a positive rate resumes from the frozen time.
Negative rates remain a separate unimplemented reverse-iteration problem.

## Finding

Setting `playbackRate = 0` resets the script-visible current time toward zero
because the current-time equation multiplies timeline progress by zero. The
compiled stylo animation also continues rendering at rate 1, so the rendered
animation advances even though the script clock reports zero.

Correct behavior is frozen-time semantics: the current time when the rate
changed is preserved, the play state can remain running, and rendered progress
stays fixed until the rate or current time changes.

## Exact validation

Fixture: a 500ms linear opacity ramp starts at rate 1, switches to
`playbackRate = 0` after approximately 100ms, and is sampled at approximately
400ms.

```text
opacity=0.653484 current=0 state=running
```

Correct output would have `currentTime` near 100ms and rendered opacity near
0.2. Instead script time is exactly zero while rendered opacity has advanced
past 0.65 at rate 1.

## Implementation note

A correct implementation cannot reuse `hold_time` directly without additional
state: this implementation currently treats any hold time as the paused play
state, while a zero-rate animation may remain running. It needs a distinct
frozen-running representation, a compiled paused-progress snapshot while the
rate is zero, and a correct transition back to positive-rate start-time
anchoring. Negative rates are a separate reverse-iteration problem.

## Post-fix validation

Dynamic zero-rate freeze, sampled after switching to zero at approximately
100ms:

```text
opacity=0.184817 current=92.40866900000002 state=running
```

Zero-rate freeze followed by restoring rate 1:

```text
frozen:opacity=0.174849 current=87.42431200000001 state=running
resumed:opacity=0.551305 current=275.65253700000005 state=running
```

The positive-rate regression probe remained correct:

```text
opacity=0.752951 current=752.9509780000001 ratio=1.0000000292183695 state=running
```
