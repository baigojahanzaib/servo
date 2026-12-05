# inc-370: Web Animations negative playback rate audit

## Status

Defect confirmed on Linux. Negative playback rates remain unimplemented.

## Finding

Switching a running forward animation to `playbackRate = -1` does not run the
effect backwards. The forward-time compiled stylo animation continues to its
end and latches finished state instead. Correct behavior requires reverse-time
iteration semantics: preserve the local time at the rate change, move backwards
through active iterations as timeline time advances, and finish at the
appropriate zero-time boundary.

## Exact validation

Fixture: a 500ms linear opacity ramp switches to `playbackRate = -1` after
approximately 300ms and is sampled at approximately 600ms.

```text
opacity=1 current=0 state=finished
```

Correct output would still be running backwards with opacity below the value at
the rate change. Instead rendering reaches the forward end state and the script
animation is finished.

## Implementation note

This cannot use the positive-rate duration-scaling representation. The compiled
stylo animation is forward-time only, so correct support needs either a
reverse-direction recompilation/re-anchoring path or explicit reverse playback
machinery that handles iteration direction, fill boundaries, and finish events.
Zero rates are handled separately in inc-369.
