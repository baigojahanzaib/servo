# inc-505 phase 1: sideways-lr / sideways-rl implementation plan

**Status**: implementation plan, greenlit per coordinator direction 2026-12-10.
Scope: `writing-mode: sideways-lr` and `sideways-rl` only. No vertical-rl TTB
shaping, no text-orientation upright/mixed — those stay deferred per the inc-505
audit phasing.

## Why this increment

Vertical writing-mode failure mass pollutes every layout arc's measurements
(css-grid alignment/positioned-items/baseline clusters, flex, multicol). The
merged inc-505 audit established that the machinery is active-but-broken, not
greenfield. Sideways is the small independent slice: uniform rotation, no
per-script glyph orientation, no vertical line breaking. It also converts real
user-facing mass on its own (rotated captions, chart labels, UI chrome) and it
retires the sideways-* in-file variants across the WPT suite.

## Probe evidence (pref-on, current tip)

Probe: two divs, `writing-mode: sideways-lr` / `sideways-rl`, 100×200px, short
text. Observed: box geometry already transposes correctly (logical width/height
map to physical height/width per the mode), but text renders horizontal and
unrotated, positioned at the block-start edge. Conclusion: **the box-level
logical/physical conversion layer is already live for sideways** (geom.rs carries
sideways-lr/rl corner mappings with unit tests; stylo parses/computes sideways;
the IFC baseline resolver treats sideways as horizontal-alphabetic at
inline/mod.rs:2861). The missing piece is exactly the rotation of the text —
confirming the phase-1 thesis: horizontal shaping is reusable as-is, what is
missing is the whole-line rotation transform.

## Spec model (css-writing-modes-4 §4.4)

Sideways values are purely presentational rotations of the horizontal layout:
- `sideways-lr`: text reads bottom-to-top; the layout is the horizontal layout of
  `vertical-lr`'s transposed geometry rotated 90° counter-clockwise.
- `sideways-rl`: text reads top-to-bottom; rotated 90° clockwise.
- Inline direction still follows `direction` (ltr/rtl), which maps to physical
  up/down after rotation.
- Line breaking, shaping, bidi: all performed exactly as in horizontal writing
  mode. The only difference is the final rotation applied when painting, plus
  the logical-coordinate transposition (already present).
- Baselines: alphabetic, same as horizontal (already correct in the IFC).

This means there is **no glyph-shaping surgery**: harfbuzz shapes horizontal
runs exactly as today; the rotation is a paint-level affine transform applied to
the inline content of each line.

## Implementation plan

### Piece 1: line-level rotation in the IFC paint path

Where lines are emitted into the display list, fragments of an IFC whose
containing writing mode `is_sideways()` need a rotation transform:
- rotate the line's contents ±90° about the line's rotation origin,
- translate so the rotated line lands at its logical position in the line box.

Implementation shape: when the IFC fragment is laid out in a sideways writing
mode, wrap the inline content fragments' paint geometry in a transform. Servo's
display list supports transforms on stacking-context-like nodes; the cheap
correct-first version computes the rotated positions geometrically at fragment
construction time (no new display-list primitive): for each glyph-run fragment,
map its logical (inline-advance, block-shift) position through the rotation into
physical x/y. Since rotation is uniform per line, this is a coordinate-space
change, not per-glyph math beyond one affine map per fragment.

Key detail decisions to settle in the dig:
1. Rotation origin: the line's logical block-start/inline-start corner mapped to
   physical, so rotated text lands inside the line box exactly.
2. Glyph advance direction: in sideways-lr the inline progression runs physical
   upward; advances along the rotated axis must flip sign per mode and direction.
3. Ascent/descent: the alphabetic baseline maps to a vertical line in physical
   space; the existing FontMetricsType selection (line.rs treats sideways as
   horizontal) is correct and must not change.

### Piece 2: inline-level box transposition correctness

Inline-block/atomic descendants inside sideways text: they are laid out in their
own writing mode; only their *position* within the rotated line rotates. Verify
with probe; expect small adjustments in the IFC item placement.

### Piece 3: block-axis details

- Line stacking in sideways: lines stack along the physical horizontal axis
  (block direction). The geom.rs conversion layer already handles this —
  validate with multi-line probes, fix residual sign/basis bugs as found.
- text-align, text-indent, floats inside sideways containers: transposed
  correctly through the existing logical layer; sweep-test only.

### Piece 4: WPT conversion sweep and ini cleanup

The css-writing-modes sideways mass plus the sideways-in-file variants in
css-grid/css-flexbox. Measure conversions per piece; honest negatives banked.

## Explicitly out of scope (phase-2+)

- vertical-rl / vertical-lr TTB glyph shaping (structurally absent — harfbuzz.rs
  never sets TTB direction; bounded-wiring per the phase-0 verdict).
- text-orientation upright/sideways in vertical modes.
- vertical text baselines (taffy crate limit, grid_item.rs:71).

## Validation plan

1. Probe-driven: the two-div probe above must render text rotated 90° with
   correct reading direction (bottom-to-top for lr, top-to-bottom for rl),
   correct box positions, correct multi-line stacking.
2. WPT measurement per piece: css-writing-modes directory plus the grid/flex
   sideways in-file mass; conversions must not regress horizontal behavior —
   full horizontal regression sweep of css-writing-modes + css-grid alignment.
3. Methodology: artifact-clean probes, steady-state captures, measurements
   banked per PR per arc rules.

## Size estimate

Small. The foundational mass (logical conversion, stylo, baseline selection) is
verified present. The implementable core is the rotation coordinate mapping in
one layout subsystem (IFC fragment emission) plus probe-driven bugfixing.
Calibration: days, not weeks — the single largest risk is display-list transform
plumbing turning out to need a new primitive rather than geometric pre-mapping,
which would roughly double the implementation piece but not the shape.
