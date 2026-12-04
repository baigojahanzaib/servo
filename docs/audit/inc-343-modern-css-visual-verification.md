# inc-343: modern CSS visual verification batch

Status: visual audit complete. This empirically verifies a batch of features
whose stylo parsing presence previously did not prove correct rendering.

## Fixture and comparison

Fixture: `/home/ubuntu/wltest/cssaudit/index.html`, served locally and rendered
in the release Feather shell on Xvfb. Chromium headless captured the same URL
as the reference. Captures:

- Feather: `/home/ubuntu/wltest/inc343-css.png`
- Chromium: `/home/ubuntu/wltest/inc343-css-chrome.png`
- Feather DOM probe: `/home/ubuntu/wltest/inc343-css.log`

## Results

| feature | result | evidence |
|---|---|---|
| `aspect-ratio` | implemented | 180px-wide box measured 100px high and rendered like Chromium |
| `color-mix()` | implemented | red/blue mix rendered purple in both browsers |
| `filter: grayscale()` | implemented | gradient panel rendered in the same dark grayscale form as Chromium |
| `backdrop-filter: blur()` | implemented in this case | striped backdrop averaged to the same peach appearance as Chromium |
| `:has()` | implemented | parent became green only with the matching child in both browsers |
| `subgrid` | no obvious visual mismatch in simple case | simple two-track probe matched Chromium visually |
| `mask-image` | **absent/non-rendering** | Feather kept the linear-gradient mask opaque to the right edge; Chromium faded toward transparent/gray as expected |
| `-webkit-line-clamp` | inconclusive | fixture construction was not isolated enough to attribute the line/ellipsis difference |

## Interpretation

The `mask-image` result is not a new discovery class: inc-10 had already
corrected the mistaken “single-flag win” recommendation and found that masking
is parsing-only with no paint implementation. This batch adds direct visual
confirmation. The pref must remain disabled; enabling it alone would make
`@supports(mask-image)` lie.

The positive results are the useful audit update: aspect ratio, color mixing,
basic filter/backdrop-filter rendering, `:has()`, and the simple subgrid case
are not merely parsed — they visibly render. They should not stay in the same
unverified bucket as masking or `bg-clip:text`.

## Follow-up

A correct mask implementation is a bounded but non-trivial graphics pipeline
item: rasterize/resolve CSS mask images and apply them as group alpha masks in
the WebRender scene, with sizing/repeat/position/composite semantics. A partial
linear-gradient-only implementation may be a useful first slice, but it must be
represented honestly in supports/serialization behavior rather than enabling
the whole pref surface prematurely.
