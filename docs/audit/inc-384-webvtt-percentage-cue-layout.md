# inc-384: WebVTT percentage cue layout

Exact Linux validation showed that a horizontal cue with explicit settings
`line:20% position:10%,line-left size:40% align:start` was rendered as if it
were a default bottom-centered cue:

```text
video box=12,138,640,360
cue box=216,399,230,42
```

The cue settings were parsed and exposed through `VTTCue` (line 20, position
10, positionAlign line-left, size 40, align start, snapToLines false), but the
renderer never consumed them when constructing cue boxes.

This implements the ordinary horizontal percentage-line case: computed
position, position alignment, constrained cue size, text alignment, line
alignment, and percentage line offsets are applied to the outer cue box. Cue
contents are wrapped in the inline background box so the outer box can use the
spec-sized cue width without extending the text background across that width.
Integer snap-to-lines positioning, vertical writing modes, regions,
base-direction-dependent start/end position alignment, and overlap avoidance
remain open scope.

Post-fix exact Linux release validation:

```text
settings cue: video box=12,138,640,360; cue box=76,202,230,42
default regression: video box=12,138,640,360; cue box=182,399,299,42
```

The settings cue now starts at 10% of the video width and 20% of the cue-area
height, while the default cue remains bottom-centered. No panic or critical
was emitted.
