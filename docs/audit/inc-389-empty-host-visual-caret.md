# Increment 389 — empty-host visual caret architecture

## Problem

A childless contenteditable host can contain a collapsed DOM caret at `(host, 0)`, but it has no
DOM text node. Servo's visual caret painter is text-fragment based: caret state lives in
`SharedTextRunData`, empty caret placeholders are attached to existing text runs, and display-list
painting starts from a `TextFragment`. Consequently the accessibility caret geometry added for
empty editing hosts does not imply that a visual caret is painted.

## Native behavior boundary

A headless Chromium CDP check verified the required web-visible behavior: focusing a childless
`contenteditable` host and collapsing the selection to `(host, 0)` leaves `innerHTML` empty and
`childNodes == 0`. The host is not normalized by inserting a DOM-visible `<br>` merely because it
receives the caret. Therefore Servo cannot fix this by mutating a placeholder line break into the
document.

## Architectural constraint

The correct mechanism needs element/box-level caret state for a host with no text run. It must
also update when the selection or focus changes. Normal visual caret updates intentionally avoid
layout by writing atomics through existing layout data, so storing a one-time boolean during box
construction is insufficient unless entering or leaving the empty-host caret state dirties the
host.

A robust design is to reference shared caret state from the host's box fragment and update that
state from `VisibleSelectionFlagUpdate`, then paint the caret during box-fragment display-list
construction using content-box geometry, writing mode, line height, alignment, and `caret-color`.
The paint geometry should share or mirror the empty-host accessibility geometry logic rather than
creating a DOM-visible placeholder.

## Verdict

This is implementable, but it is not a small reverse translation or test-harness bug. It requires
a new script-to-layout caret-state path because the current path is fundamentally text-run based.
Do not implement it by inserting `<br>` into the web-visible DOM.
