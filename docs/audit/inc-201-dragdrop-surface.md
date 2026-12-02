# Increment 201 — drag & drop API surface verified complete

## Probe results (release, title-channel)

- `DataTransfer` constructor works; items/types collections present
- `setData`/`getData` roundtrips correctly (`text/plain` write → read-back)
- `DataTransferItem`, `DataTransferItemList`, `DragEvent` all present

## Ceiling note

DOM-level verification is the harness ceiling: interactive drag sequences
(mouse-driven dragstart → dragover → drop) can't be probed — xdotool input
doesn't reach web content in feather (known harness limitation). What this
verifies: the full API surface real dnd libraries (react-dnd, sortable
implementations) feature-detect against, plus the data roundtrip path. What
stays unverified: the interactive event sequence firing, drop-position hit
testing, drag-image rendering.

## Table update

Drag & drop: PARTIAL → surface-verified. Interactive-path verification blocked
on the input harness, same as other input-dependent rows.
