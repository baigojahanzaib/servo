# inc-282: flex/grid editing boundaries

## Measured defect

Inline-level flex/grid containers contain blockified items, but deletion treats the container itself as a purely inline node. Backward delete after an inline-flex/grid container and forward delete before one therefore return without crossing the item boundary. WPT expects text to move across those boundaries.

Examples:

- `<div style=display:inline-flex><span>abc</span><span>def</span></div>[]ghi` should merge `ghi` into the final item
- `012[]<div style=display:inline-flex><span>abc</span><span>def</span></div>` should pull `abc` out of the first item

## Implementation

Treat inline-level flex/grid containers as needing block-boundary deletion logic even when their outer display type is inline. In addition, `split_the_parent` does not serialize placeholder line breaks for flex/grid containers or items: flex/grid item boundaries are layout structure, not `<br>` content.

Validation on the exact release tree:

| matrix | before | after | result |
| --- | ---: | ---: | --- |
| delete | 7780/7842 | 7784/7842 | four compare-innerHTML assertions fixed, zero regressions |
| forwarddelete | 7433/7491 | 7435/7491 | two compare-innerHTML assertions fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | unchanged |

The fixed cases are the inline-flex and inline-grid variants of backward delete after a container, backward delete at the start of the first item, and forward delete before a container. Six newly passing stale expectations were pruned from WPT metadata.



## Display-contents experiment (refuted for this increment)

Classifying transparent `display:contents` flex/grid items as editing block nodes did not fix any of the sixteen display-contents assertions. Backward deletion changed from incorrect wrapper nesting to a no-op, and forward deletion remained incorrect. That partial experiment was removed from the implementation; the display-contents cluster needs a separate block-merging design rather than display classification alone.
