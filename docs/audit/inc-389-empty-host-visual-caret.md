# Increment 389 — empty-host visual caret architecture

## Problem

A childless contenteditable host can contain a collapsed DOM caret at `(host, 0)`, but it has no
DOM text node. Servo's visual caret painter was text-fragment based: caret state lived in
`SharedTextRunData`, empty caret placeholders were attached to existing text runs, and display-list
painting started from a `TextFragment`. Consequently the accessibility caret geometry added for
empty editing hosts did not imply that a visual caret was painted.

## Native behavior boundary

A headless Chromium CDP check verified the required web-visible behavior: focusing a childless
`contenteditable` host and collapsing the selection to `(host, 0)` leaves `innerHTML` empty and
`childNodes == 0`. The host is not normalized by inserting a DOM-visible `<br>` merely because it
receives the caret. Therefore Servo cannot fix this by mutating a placeholder line break into the
document.

## Implemented mechanism

Childless editing hosts now receive element/box-level caret state instead of a DOM-visible or
text-run-only placeholder:

* box construction recognizes childless editing hosts and initializes shared caret paint state
  from the current document selection;
* `VisibleSelectionFlagUpdate` updates that state without requiring layout, matching ordinary text
  caret updates;
* the shared state is propagated through box fragments, including positioned/layout-root fragment
  wrappers; and
* box-fragment display-list construction paints the caret using content-box geometry, line height,
  text alignment, text indent, writing mode, focus state, caret blinking, and `caret-color`.

The implementation does not mutate the DOM and does not insert `<br>` into the web-visible document.

## Validation

Linux compile validation passes with `cargo check -p servo --no-default-features --features
harfrust`. The `test_empty_contenteditable_paints_visual_caret` webview pixel test verifies that a
blue caret is painted in an absolutely positioned childless host after focus and selection collapse,
and that it disappears after the selection is removed. The test uses a painted host background to
ensure that caret paint order is visible above the host background.

## Remaining limitation

Caret height for `line-height: normal` currently uses the computed font size rather than the first
font's line-gap metric because box-fragment display-list construction does not have access to font
metrics. Explicit numeric and length line heights are honored. Empty inline-level editing hosts use
the same box-fragment mechanism when inline layout creates a fragment for them, but they do not yet
have dedicated pixel coverage.
