# inc-318: close forward-seek races for in-flight audio/video frames

## Defect

The inc-316 forward-seek discard window was evaluated too early in both media
branches.

Video evaluated the discard threshold before GL frame extraction and before
the presenter-stash backpressure wait. A pre-target frame could pass that
check just before a seek was armed, block behind a full stash, and then enter
the stash after the seek cleared it.

Audio evaluated the threshold before its clock-pacing hold. That hold can
wait across a seek, so a pre-target frame could likewise pass the early check
and then reach audible output after the seek — a residual tape-fast-forward
path.

## Fix

Video now re-tests the forward discard window while holding the presenter
stash lock, immediately before pushing the frame. Seek arming writes the
atomic threshold before taking that same lock to clear stale frames, so the
lock ordering closes the clear/push race. The one-shot forward clock anchor
is also consumed on this final video push path rather than at decode-check
time.

Audio now re-tests the discard window after the pacing hold and immediately
before audible output. Late pre-target frames are dropped instead of played;
if the seek window was armed while the frame was held, the target clock anchor
can still be consumed there.

## Validation

Exact-commit release build passed.

Explicit ok.ru seek to 30 seconds:

- one discard window armed at `target=30.000`, original delta 27.691;
- the late-path fix was exercised exactly:
  - `audio drop-late media_time=2.814`
  - `video drop-late media_time=2.502`
- one target clock anchor fired at `target=30.000`, first media time 30.014;
- no corrective seek relapse followed;
- total CPU sample: 134.0%;
- zero panics, GStreamer criticals, or corruption messages.

Presenter diagnostic ticks still print raw PTS without the captured shift,
so apparent pre-target `front=Some(...)` values in that diagnostic are not by
themselves proof of wrong media-time presentation. If further pacing issues
remain, the next diagnostic should print both raw PTS and captured shift.
