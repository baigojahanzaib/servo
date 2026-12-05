# inc-365: content-visibility audit

## Status

Defect confirmed on Linux. No production fix is included in this audit.

## Finding

`content-visibility` is not effective end-to-end. A child inside a
`content-visibility: hidden` container still lays out and paints normally.
This is stronger than the previously noted missing `auto` skipped-state
tracking: even the always-hidden state does not hide content.

## Exact validation

Fixture: a red visible control followed by a blue 200×100 child inside a
`content-visibility: hidden` container.

Observed output:

```text
contentVisibility= contain= childH=100
pixel counts: red=9958 blue=20061
```

Correct behavior requires the blue child to be skipped and therefore absent
from the painted output. Instead, the blue rectangle paints at essentially its
full 20,000-pixel area while the red control also paints normally. The child
border-box height remains 100px.

## Implementation note

Stylo contains content-visibility parsing and containment adjustment code, but
the adjustment entry points are Gecko-gated and Servo has no skipped-state
tracking. Treating `auto` content as visible is the benign failure direction,
but `hidden` must still suppress rendering; that distinction makes this a
correctness defect rather than only a performance gap.
