# inc-365: content-visibility audit

## Status

Partially fixed on Linux. The longhand is now enabled for Servo and
`content-visibility: hidden` suppresses painting of descendants while still
painting the element's own box. Layout/size containment and skipped-state
optimization remain incomplete.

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

## Post-fix validation

Simple paint fixture with a red control and a blue child inside the hidden
container:

```text
red=9958 blue=0
```

Own-box regression fixture with a green background on the hidden element and a
blue child:

```text
green=19966 blue=0
```

Script/layout probe after the fix:

```text
hidden contentVisibility=hidden
control contentVisibility=visible
control rect=200x100
hidden child rect=200x100
```

The child geometry remains measurable because this increment suppresses paint
traversal only; it does not implement full size/layout containment or skipped
layout. Hidden-state propagation is captured in fragment-tree order during
stacking-context construction, so absolutely positioned descendants are
suppressed even when painted through an ancestor stacking context. The original absolute-positioned diagnostic appendix was unsuitable for
pixel validation in this build because even a no-`content-visibility` control
blanked in that configuration, so validation used the simpler non-positioned
fixtures above.

Positioned-descendant regression validation:

```text
hidden: red=9958 blue=0
control: red=9958 blue=20000
```
