# inc-408: WebVTT automatic snap-to-lines ordering

## Baseline

The controlled `caption-autoline-v2.html` fixture exposes two simultaneous
showing caption tracks on one video. On the pre-change release binary both cues
were laid out as ordinary flex items because snap-to-lines `line:auto` produced
no inline positioning style:

- `FIRSTCAPTION`: `box=201,358,260,42`
- `SECONDCAPTION`: `box=174,400,316,42`

They happened not to overlap because the cue container is a column flexbox, but
the order was backwards for the WebVTT automatic-line algorithm. The first
showing track has computed line `-1` and must be lower; the second showing track
has computed line `-2` and must be one line higher.

## Mechanism

`VTTCue::horizontal_percentage_positioning_style()` returned `None` whenever a
snap-to-lines cue had `line:auto`. That made automatic cues fall back to static
flex layout rather than the WebVTT computed-line model.

## Implementation

`rules_for_rendering.rs` now derives the automatic computed line from the cue's
owning track and the ordered list of showing WebVTT tracks: the first showing
track receives `-1`, the second `-2`, and so on. The positioning helper consumes
that line for horizontal snap-to-lines `line:auto` cues.

## Validation

Exact release validation on the controlled two-track fixture now produces:

- `FIRSTCAPTION`: `box=201,416,260,42` (lower, line `-1`)
- `SECONDCAPTION`: `box=174,374,316,42` (one caption-height higher, line `-2`)

Regression probes:

- default single-track caption moved from `box=182,399,299,42` to
  `box=182,416,299,42`, because an automatic first-track cue now follows the
  line-`-1` model rather than the incidental flex content-box/padding position;
- explicit numeric `line:2` remained unchanged at `box=76,221,156,42`;
- exact `cargo check -p servo --test accessibility --features bundled_freetype`
  passes.

## Remaining scope

This implements automatic per-track line selection, not full collision
avoidance. Multiple simultaneously active cues in the same track can still
overlap; complete overlap avoidance requires layout-aware movement of generated
cue boxes. Regions, vertical writing-mode positioning, and bidi-dependent
position alignment also remain open.
