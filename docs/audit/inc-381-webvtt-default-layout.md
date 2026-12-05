# inc-381: WebVTT default caption layout

Baseline exact Linux AT-SPI validation showed that an active default WebVTT cue
was exposed at the top-left of the video rather than bottom-centered above the
controls:

```text
video box=12,138,640,360
caption box=12,138,299,42
```

The cause was the media-control stylesheet: cue boxes were absolutely
positioned but were never assigned any inset or alignment, so they remained at
their static top-left position. The implementation now lays cue boxes out in
the cue container as a bottom-aligned, horizontally centered column. This is a
scoped implementation of the ordinary default-caption case; full WebVTT cue
settings/regions remain separate open scope.

Post-fix exact Linux release validation:

```text
video box=12,138,640,360
caption box=182,399,299,42
```

The caption is horizontally centered within the 640px video and bottom-aligned
inside the cue area immediately above the 40px controls. No panic or critical
was emitted.
