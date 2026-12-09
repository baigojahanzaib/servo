# inc-498 — shape-outside layout arc: decomposition

**Status**: decomposition complete, implementation not started. **Audience**: the implementer of the arc (fresh-context lane session).

## Problem statement

`shape-outside` parses and computes fully (including the css-shapes-2 `shape()` function since servo#1197), but **servo layout consumes nothing**: zero references to the property exist in components/layout. css/css-shapes is the largest remaining contiguous failing CSS block (~8.9% pass, 6,153 failing subtests at the Dec 9 inventory). The dominant cost is 219 reftest files exercising float wrapping around shape contours.

## Feature semantics (css-shapes-1)

`shape-outside: <basic-shape>` on a **float** causes inline content (and other floats) wrapping around it to follow the shape contour instead of the rectangular margin box. Line boxes are shortened per-vertical-position: at each block offset within the float's vertical extent, the available inline space is bounded by the shape's contour intersection at that height (plus `shape-margin` inflation). Outside the shape's vertical/horizontal extent the float imposes no contour constraint (but still imposes its rectangular float constraint for placement/clearance purposes per css-floats).

## Test-file decomposition (219 reftest files + parsing files)

| bucket | files | content | sequencing note |
|---|---|---|---|
| supported-shapes/circle+ellipse | 79 | contour wrapping for radial shapes | the core mechanism — implement first |
| supported-shapes/inset+polygon | 42 | polygonal contours incl. rounded corners | same machinery, polygon vertex rounding needs the radius plumbed into contour math (round modifier landed in #1199) |
| supported-shapes/shape+path | 9 | css-shapes-2 shape()/path() contours | complex curves — defer within arc |
| shape-box | 100 | reference-box variants (margin-box/border-box/padding-box/content-box) | independent multiplier — implement after basic contour works, it's a coordinate-transform on the same machinery |
| shape-image | 73 | alpha-channel threshold contours from images | SEPARATE concern — image decode + per-row alpha scanning; defer last or split out |
| values | 63 | unit/serialization variants of the above | no new machinery |
| assorted+formatting-context+tests | ~65 | mixed | mixed |

Honest note: file counts include -ref files; unique behavior coverage is roughly half the file count.

## Layout architecture entry points

servo's float machinery is **band-based** (`components/layout/flow/float.rs`, 1155 lines):

- `FloatContext` tracks placed floats; `FloatBandTree` is a persistent tree of `FloatBand`s — each band is a vertical range with a constant inline intrusion per side (left/right).
- `PlacementAmongFloats` computes where a new float or inline content fits given the bands.
- Inline layout queries the bands per line to shorten line boxes.

**This is well-matched to shape-outside**: rectangular floats are the degenerate case where intrusion is constant across the band. shape-outside generalizes intrusion to a *function of block position* within the band. Implementation shape:

1. **Contour representation**: when laying out a float whose style has `shape-outside` non-none, compute the shape's contour as a vertical-position→inline-intrusion function over the float's margin-box-relative extent, inflated by `shape-margin`. Basic shapes resolve against the reference box (default margin-box for shape-outside... verify — spec says margin-box default yes).
2. **Band generalization**: either (a) extend FloatBand to carry an optional contour function, with line-fitting code consulting it, or (b) keep bands rectangular but subdivide finely — NO, (b) is a hack; (a) is the honest design. The query interface: given block range [y0,y1), maximum intrusion on each side. For line fitting the query is per-line-height so a max-over-range query suffices.
3. **Consumption sites**: wherever inline layout or float placement queries band intrusion — `PlacementAmongFloats` and the inline line fitting in flow/inline/.
4. **Contour math per shape type**: circle/ellipse → half-width as function of y (ellipse equation); inset → rectangle with border-radius corner clipping (round support); polygon → edge-intersection scan per y (standard scanline), vertices rounded per the round radius when present (css-shapes-1 rounding clamp rules — clamp to tan(angle/2)·segment/2); path()/shape() → full bezier/arc scanline — hardest, defer.

## PR decomposition (single-concern, independently mergeable)

1. **PR-1: contour plumbing for circle/ellipse** — the vertical-function infrastructure + radial shapes. Largest single conversion (79 files). Includes shape-margin inflation.
2. **PR-2: inset+polygon contours** — scanline polygon intersection, border-radius corners for inset, round-modifier vertex rounding for polygon.
3. **PR-3: reference-box variants** — shape-box resolution against non-default boxes (coordinate transform before contour computation). 100 files but mechanically simple once PR-1 exists.
4. **PR-4: shape()/path() contours** — curve scanline; small file count, high complexity — consider deferring honestly.
5. **PR-5: shape-image** — alpha-threshold image shapes — separate concern, may warrant its own arc (image decode integration).

Non-goals: shape-inside (inverse, content inside contours — separate feature, no layout presence either); shape-image-threshold nuances beyond baseline.

## Validation protocol

Harness per standing rules: `./mach test-wpt --release <paths> --log-wptreport`, regen metadata via `./mach update-wpt`, negative sweep across css-shapes + floats + css-masking, archived-binary exoneration for any apparent regression (/tmp/basebin or fresh archive). Reftests need actual rendering correctness — the harness catches pixel mismatch, so pass conversion IS the validation.

## Known pre-existing defects in the area (exonerated, do not re-investigate)

- shape-outside-interpolation crash: pre-existing, reproduces on pre-window binary.
- half-border-box keyword parse failures, sibling-index() position failures: pre-existing at tip (verified during #1199 sweep).
- shape-outside-composition metadata anomaly (128/140, no .ini generated): uninvestigated.
