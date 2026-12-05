# inc-412: horizontal snap-to-lines WebVTT overlap avoidance

## Baseline defect

After automatic per-track line selection, simultaneous cues from the same track
still receive the same automatic line. Because those cue boxes are absolutely
positioned, they exactly overlap instead of using the WebVTT overlap-avoidance
loop. The controlled same-track fixture `/home/ubuntu/wltest/caption-overlap.html`
with two simultaneous one-line cues produced both boxes at exactly `y=416` in a
640×360 video before this change:

```text
OVERLAPFIRST  box=196,416,271,42
OVERLAPSECOND box=169,416,324,42
```

The expected behavior for ordinary one-line cues is that the first remains at
automatic line -1 while the second moves upward by one first-line step, matching
the relative ordering already validated for two separate tracks.

## Implementation

Horizontal snap-to-lines cue boxes now run a scoped layout-aware overlap loop
after being appended to the cue container. The implementation measures the cue
container, prior output cue boxes, and the current cue box through ordinary
synchronous layout box queries. If the current box overlaps prior output or is
outside the title area, it is moved in `lh` units in the direction dictated by
the sign of its computed line: negative/bottom-anchored lines move upward first;
nonnegative/top-anchored lines move downward first. If the box reaches the edge
of the title area, the algorithm restores the specified position and tries the
opposite direction once, following the WebVTT switch-direction model. If both
directions fail, the cue box is removed.

Using `lh` as the transform unit avoids hard-coding a pixel line height: after
the normal-line-height metrics fix, the unit resolves against the cue's font
metrics in layout. Repeating the layout query after each movement also means
multi-line cue heights participate in overlap detection instead of assuming all
cues are one line high.

The loop is scoped to horizontal snap-to-lines cues. Percentage-line cues use a
different closest-position algorithm in the specification; vertical writing
modes are still blocked by orthogonal-flow layout; regions remain unimplemented.

## Validation

Compile validation:
`SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

Exact release visual validation uses white glyph-row extraction from full-screen
captures because page JavaScript cannot inspect the user-agent shadow tree. The
controlled same-track fixture now paints both cues, vertically separated by one
caption line:

```text
OVERLAPSECOND glyph rows 382-407, x172-491
OVERLAPFIRST  glyph rows 423-448, x198-467
```

The corresponding AT-SPI probe exposes the moved second cue at the expected
`box=169,374,324,42`; the first cue is still painted at the bottom but is absent
from the AT-SPI tree, with a stale defunct node in its place. That is an
accessibility-tree update/exposure side defect rather than evidence of a
rendering overlap and is documented as follow-up scope below.

Regression fixtures in the same release build:

```text
default caption:    glyph rows 423-448 (unchanged bottom-centered rendering)
numeric line:2:     glyph rows 228-253 (unchanged numeric positioning)
positive overlap:   glyph rows 145-170 then 187-212 (downward avoidance)
multiline overlap:  glyph rows 340-365, 382-407, then 424-449 (no overlap)
```

No panics, GStreamer criticals, or corruption diagnostics appeared in the
release logs for these probes.

## Remaining scope

This is not yet the full specification algorithm. The first-line step uses the
outer cue box's `lh` unit rather than a direct measurement of the first line
box; boundary checks use the whole cue border box rather than only the first
line box; transparent control occlusion is approximated by the existing cue
container rather than explicit output boxes for controls; and the percentage-line
closest-position search, vertical writing modes, regions, and bidi-dependent
position alignment remain open. The iterative loop is bounded at 64 movements
and removes the cue if no non-overlapping position is found.

The painted lower cue's absence from the AT-SPI tree in the same-track overlap
fixture is a separate accessibility-tree update/exposure defect exposed by this
validation. It needs a dedicated dig; it is not caused by continued visual
overlap, as the screenshot glyph probe shows both cue texts painted and
separated.
