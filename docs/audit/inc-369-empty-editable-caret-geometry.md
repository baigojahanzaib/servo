# Increment 369 — empty editable caret geometry

## Problem

The synthetic empty editable `TextRun` added in inc-366 had no bounds or character metrics.
AccessKit's empty-text-run contract requires the run bounds to already be the degenerate caret
rectangle, with explicitly empty character position and width arrays. Without that geometry,
platform text-range queries cannot locate a caret in an empty contenteditable host.

## Mechanism

When an empty editing host is updated from layout, its synthetic empty text run now receives:

- zero-width horizontal insertion-point bounds at the host content-box inline-start edge;
- a height derived from the host's computed font, line-height, and first available font metrics;
- writing-mode-aware vertical insertion-point bounds for vertical text;
- explicitly empty character position and width arrays.

Geometry changes mark the host as having a damaged descendant so the synthetic child is included
in subsequent accessibility tree serialization.

This is logical caret geometry derived from the host's content box and style. It does not depend
on a DOM text node, which empty hosts do not have.

## Validation boundary

Linux engine tests validate:

- an empty contenteditable caret exposes a zero-width, positive-height insertion rectangle;
- character positions and widths are present and empty;
- border and padding are excluded correctly by using the content-box start edge;
- a style mutation changing padding and line-height updates the exposed caret rectangle;
- `writing-mode: vertical-rl` exposes a zero-height insertion rectangle at the first vertical line's right edge.

This validates engine serialization only. It is not native macOS VoiceOver validation.

## Remaining limitations

- This does not implement or verify the visual caret for a contenteditable host with no DOM text
  node; visual caret painting remains a separate layout/editing issue.
- Empty-line alignment details such as centered text are approximated by the content-box start
  edge rather than a laid-out empty line fragment.
- Inline editing hosts fragmented across lines and complex vertical-writing-mode details beyond the
  first-line start edge remain approximate.
