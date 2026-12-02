# inc-231 — horizontal scrollability query

## Verdict

The compositor scroll tree can answer the missing browser-chrome arbitration question directly: whether horizontal input scrolling can currently move toward the minimum or maximum horizontal scroll offset at a hit-tested point. This is a small immutable query over state Servo already owns; it does not guess from DOM geometry or inject JavaScript.

`WebView::horizontal_scrollability(point)` now hit-tests the point, walks the first hit per pipeline, and unions horizontal edge state across inclusive scroll ancestors. The iframe-aware first-hit-per-pipeline walk mirrors input scroll propagation. Scroll nodes insensitive to `ScrollType::InputEvents` (for example `overflow: hidden`) are skipped so chaining reaches the same kind of ancestor that a real wheel scroll would use.

## Why not `InputEventResult`

Wheel input is batched after dispatch. Multiple deltas can combine into one scroll operation, and a combined operation can be partially consumed before reaching an edge. A per-input-event consumed flag would therefore be both late and ambiguous. The pre-gesture edge query matches the decision browser chrome actually needs: should this horizontal gesture be given to content or considered for history navigation?

## Verification

- `cargo check -p servo --lib` passes on macOS.
- New `servo-paint-api` compositor tests pass for both horizontal edge state and chaining through an input-insensitive `overflow: hidden` child.

## Remaining integration constraint

The query covers compositor scroll consumption only. Pages with non-passive wheel listeners can still prevent default and implement custom horizontal behavior without a scrollable overflow node. A conservative shell recognizer should treat non-passive wheel hit state as a separate follow-up signal before claiming full Chromium-equivalent arbitration.
