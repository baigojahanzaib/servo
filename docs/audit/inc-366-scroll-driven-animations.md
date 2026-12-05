# inc-366: scroll-driven animations audit

## Status

Defect confirmed on Linux. No production fix is included in this audit.

## Finding

CSS `animation-timeline: scroll()` is ineffective end-to-end. The declaration
is not exposed through computed style and does not bind animation progress to
the scroll position; the animation instead behaves as an ordinary time-based
animation and reaches its end state.

## Exact validation

Fixture: a horizontal scroller is positioned exactly halfway through its scroll
range (`scrollLeft=400`). Its subject animates width from 0 to 200px over a
one-second linear animation with `animation-timeline: scroll(self inline)` and
fill mode `both`.

Observed after the time-based duration elapsed:

```text
width=200 scroll=400 cs=
```

Correct scroll-driven behavior would hold the subject near the half-way width
(100px) because the scroller is halfway through its range. Instead the width is
the final 200px and the computed `animation-timeline` value is empty.

## Implementation note

Stylo contains scroll-timeline property types and matching machinery, but the
relevant animation update tasks are in the Gecko-only style path. Servo has no
scroll-timeline source resolution or scroll-position clock integration, so this
is an absent engine feature rather than a small serialization defect.
