# inc-231 — horizontal scrollability query

## Verdict

The compositor scroll tree can answer the missing browser-chrome arbitration question directly: whether horizontal input scrolling can currently move toward the minimum or maximum horizontal scroll offset at a hit-tested point. This is a small immutable query over state Servo already owns; it does not guess from DOM geometry or inject JavaScript.

`WebView::horizontal_wheel_input_state(point)` now hit-tests the point, walks the first hit per pipeline, and unions horizontal edge state across inclusive scroll ancestors. It also reports whether hit-tested content has a non-passive wheel listener, letting the embedder conservatively yield to script-controlled horizontal behavior. The iframe-aware first-hit-per-pipeline walk mirrors input scroll propagation. Scroll nodes insensitive to `ScrollType::InputEvents` (for example `overflow: hidden`) are skipped so chaining reaches the same kind of ancestor that a real wheel scroll would use.

## Why not `InputEventResult`

Wheel input is batched after dispatch. Multiple deltas can combine into one scroll operation, and a combined operation can be partially consumed before reaching an edge. A per-input-event consumed flag would therefore be both late and ambiguous. The pre-gesture edge query matches the decision browser chrome actually needs: should this horizontal gesture be given to content or considered for history navigation?

## Verification

- `cargo check -p servo --lib` passes on macOS.
- New `servo-paint-api` compositor tests pass for both horizontal edge state and chaining through an input-insensitive `overflow: hidden` child.

## Remaining integration constraint

The listener bit is deliberately conservative because it is hit-test state rather than proof that a particular gesture was preventDefaulted. That is appropriate for browser-history gestures: incorrect navigation is much worse than occasionally leaving navigation unused on script-heavy pages.
