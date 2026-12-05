# inc-380: `Animation.reverse()`

## Result

`Animation.reverse()` is exposed. It negates the current playback rate and
plays with the specification's auto-rewind behavior, so reversing mid-flight
preserves the current local time while reversing direction, and reversing a
finished forwards animation starts backwards from its end. The inactive-timeline
and infinite-effect backwards edge cases raise `InvalidStateError` as required.

Exact Linux release validation:

```text
mid-flight reverse: api=function opacity=0.281877 current=281.87655900000004 rate=-1 state=running
finished reverse: opacity=0.069053 current=34.52647500000012 rate=-1 state=running
```

The rendered opacity tracks the reversed decreasing script time in both probes.
The second probe has ordinary timer/frame scheduling delay, but its opacity and
current time remain on the same reversed 500ms timeline.
