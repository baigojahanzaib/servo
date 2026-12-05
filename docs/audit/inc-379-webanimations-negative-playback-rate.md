# inc-379: Negative Web Animations playback rates

## Result

Negative nonzero `playbackRate` values now affect the compiled animation instead
of retaining the historical forward rate-1 rendering path. The forward-time
stylo representation uses the rate magnitude for duration scaling, inverts the
compiled playback direction, and re-anchors the inverse-direction animation at
the current position. `play()` also applies the direction-dependent auto-rewind
rule: backwards playback starts from the effect end when its current time is
unresolved or already at/before zero.

The exact validation covers ordinary single-iteration normal-direction finite
animations, including changing rate mid-flight, initially negative `play()`,
and pausing while running backwards. Multi-iteration anchoring, nonzero
`iterationStart`, fractional iteration counts, and alternate-direction boundary
behavior remain more intricate than the ordinary case and are not claimed by
this increment.

Exact release validation on Linux:

```text
mid-flight switch: opacity=0.326343 current=326.3427570000001 state=running
initial backwards play: opacity=0.499724 current=249.861833 state=running
paused backwards playback: opacity=0.345109 current=345.1086590000002 state=paused
positive-rate regression: opacity=0.740128 current=740.128412 ratio=0.9999994433398404 state=running
zero-rate regression: frozen opacity=0.182667 current=91.33332300000001; resumed opacity=0.539315 current=269.657654
```

In each negative-rate probe the rendered opacity matches the decreasing script
current time rather than continuing forward; timing offsets come from normal
frame/scheduling jitter.
