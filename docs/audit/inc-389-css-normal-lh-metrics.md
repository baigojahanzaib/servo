# inc-389: CSS `lh` with `line-height:normal`

## Baseline

Servo resolved `lh` lengths to zero when `line-height` was `normal`. Exact direct probe:

```text
top:2lh -> 0px
top:2em -> 72.6px
```

Explicit non-normal line-height did resolve correctly (`line-height:1.15; top:2lh -> 83.483px`), isolating the defect to normal line-height metric resolution rather than `lh` unit handling as a whole.

## Implementation

Carry the first available font's normal line height (`line_gap` in Servo font metrics, despite the misleading field name) through the style-system font metrics provider, and use it when resolving `line-height:normal` for font-relative units. The query uses the used font size so font-size adjustment and minimum font-size handling scale the metric consistently with other font-relative units. This is a general CSS metrics fix independent of WebVTT; WebVTT's numeric snap-to-lines implementation is one consumer.

## Investigation note

An earlier validation appeared to refute this fix, but that run was contaminated by a stale pre-fix `feather-ui` process still serving the probe. The stale process was discovered later while validating WebVTT numeric lines, so the honest-negative conclusion itself was invalid and this implementation is being revalidated independently.

## Validation

Exact release validation used a clean harness that kills `feather-ui` before and after each run, eliminating the stale-process contamination above.

Direct font-unit probe at `font:20px sans-serif; line-height:normal`:

```text
em:40px, ex:20px, ch:26px, cap:37.1333333333333px, ic:40px,
lh:46.5666666666667px, rlh:37.2666666666667px
```

The element was positioned with `top:2lh`, so the normal `lh` metric is approximately 23.283px per line. This matches DejaVu Sans' `hhea` line-height ratio (2384/2048 = 1.1640625) at the 20px used font size.

Layout equality probe with `width:10lh` and ten normal-line-height text lines:

```text
width=232.83333333333334 height=232.83333333333334 ratio=1
```

WebVTT regressions remain exact:

```text
line:2 cue: video box=12,138,640,360; cue box=76,221,156,42
percentage regression: video box=12,138,640,360; cue box=76,201,230,42
default regression: video box=12,138,640,360; cue box=182,400,299,42
```

## Remaining scope

This implements first-font normal line-height metrics for ordinary font-relative-unit resolution. Root-element circularity, percentage/zoom interactions, dynamic webfont metric invalidation, and select-element fixup have separate WPT failure expectations and are not claimed closed without exact WPT runs.
