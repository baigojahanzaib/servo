# Increment 438: percentage-line WebVTT overlap adjustment

## Finding

WebVTT overlap avoidance is not limited to snap-to-lines cues. For horizontal cues whose
snap-to-lines flag is false, the rendering algorithm first applies line alignment and then, if the
cue overlaps earlier output or leaves the video rendering area, moves it to the closest position
where it neither overlaps nor leaves the title area. Equidistant positions prefer the highest one.

Servo previously only ran its overlap loop for snap-to-lines cues. Percentage-line cues therefore
kept their nominal percentage position even when they overlapped an earlier cue. WPT's mixed
integer/percentage overlap cases depend on this behavior: in the move-up case a `line:48%` cue must
move upward just enough to clear an earlier integer-line cue rather than jump by a whole line.

## Implementation

Cue rendering now measures all earlier output cue boxes, not only when the current cue is
snap-to-lines. Horizontal percentage-line cues use a scoped continuous vertical adjustment: upward
and downward pixel displacements are evaluated against horizontally overlapping output boxes and the
title-area bounds, and the smaller displacement wins with upward preferred on ties. The adjustment is
applied as a pixel `calc()` offset from the percentage line before ordinary line-alignment
translation. Snap-to-lines overlap behavior is unchanged.

## Validation

Exact Linux release validation used cache-busted copies of the overlap fixture. In a 640×360
video, an integer `line:5` cue occupied `y=346..388`:

- Upward movement: a following `line:60%` cue moved to `y=304..346`, exactly clearing the integer
  cue above it instead of remaining overlapping near its nominal percentage position.
- Downward movement: a following `line:70%` cue moved to `y=388..430`, exactly clearing the integer
  cue below it.
- Bottom-boundary movement: a single `line:100%` cue moved back inside the title area to
  `y=415..457`.
- Regressions: same-track snap-to-lines overlap remained separated (`OVERLAPFIRST` `y=416..458`,
  `OVERLAPSECOND` `y=374..416`); the default caption remained bottom-centered at `y=416..458`;
  per-track automatic lines remained at `y=416..458` and `y=374..416`; explicit WebVTT settings
  remained at `x=76,y=201` for the settings cue.
- All validation runs had zero panics and zero criticals.

The release-validation build was made before rebasing over unrelated accessibility-transform
updates; exact post-rebase compile validation is recorded in the pull request.

## Remaining limitations

- The closest-position search is vertical-only; horizontal movement is not yet considered.
- Regions, vertical writing modes, and bidirectional start/end resolution remain outside this scoped
  implementation.
