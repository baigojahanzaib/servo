# inc-317: forward-seek discard arming must use the pre-reanchor clock

## Defect

Forward MSE passthrough has two cooperating mechanisms:

- a speculative forward-discontinuity reanchor, originally added for live-edge
  leaps whose intermediate media does not exist;
- a media-time discard window, which prevents presentation of frames skipped
  by an explicit forward seek.

They were ordered incorrectly. The discontinuity reanchor ran first and only
then did the discard path compute `seek_delta` from the mutated clock. In the
near-frontier case the speculative reanchor can land at or near the seek
target, making a large user seek look sub-second and suppressing the discard
window. That re-admits the exact pre-target frames the seek was supposed to
skip and can recreate the inc-316 catch-up/fast-forward loop.

## Fix

Capture the media clock once before any speculative discontinuity reanchor and
use that pre-reanchor value when deciding whether to arm the forward discard
window. The speculative live-edge heuristic itself is unchanged.

## Validation

Exact-commit release build passed.

Explicit ok.ru seek to 30 seconds:

- forward discontinuity reanchor still fired for the live-edge heuristic:
  `2.12 -> 7.29 (frontier 2.3)`;
- discard arming now correctly used the original clock distance:
  `target=30.000 delta=27.875` (previously this run shape computed only the
  post-reanchor remainder);
- exactly one target clock anchor fired: `target=30.000`,
  first media time `30.014`;
- no corrective seek relapse followed;
- total CPU sample: 101.4%;
- zero panics, GStreamer criticals, or corruption messages.

This is primarily a correctness-ordering fix. The common explicit-seek path
already worked after inc-316; this closes the remaining edge case where the
speculative reanchor can suppress discard arming entirely.
