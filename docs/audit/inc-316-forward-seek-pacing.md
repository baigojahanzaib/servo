# inc-316: MSE forward-seek pacing and the ok.ru CPU/seek storm

## Symptom

On real hardware, `https://ok.ru/video/9655155100317` consumed several CPU
cores while media time advanced much faster than wall time. The player then
issued repeated corrective forward seeks in approximately 15.3 second steps.

Pre-fix local measurements:

- total CPU: ~532%
- `Script#1`: ~76%
- eight llvmpipe raster threads: ~39–46% each
- media advanced about 12 minutes in 30 seconds
- 728 forward-seek passthroughs and 202 discard arms in one run

## Mechanism

Forward MSE seeks intentionally use passthrough: the byte stream is not reset,
and decoded frames before the seek target are dropped. The missing piece was
the media clock. It stayed at the pre-seek position while decode chewed the
skipped interval.

When the first frame at the target arrived, it was therefore far ahead of the
clock. The presenter treated this as catch-up. Its correction is bounded to
+0.5 seconds per frame, but at up to 125 presenter frames per second that is
still as much as 62.5 media-seconds per wall-second; measured playback ran at
roughly 9–15x realtime. The inflated position caused the site player to issue
more corrective forward seeks, which armed more decode-and-drop intervals,
producing the CPU and seek feedback storm.

A first partial fix pinned the reported position at the seek target while the
discard window was active. That reduced seeks from 728 to 80 and total CPU
from ~532% to ~469%, but media still advanced about 4.5 minutes in 30 seconds.
This confirmed position reporting was part of the feedback loop but not the
root pacing defect.

A second experiment lowered the forward-refeed threshold to 5 seconds through
a temporary local knob. That was refuted: the run still had 552 forward
passthroughs and 222 discard arms with only three real resets, plus much worse
presentation cadence. Large refeeds are not the correct fix for this defect.

## Fix

Forward-discard arming now also arms a one-shot clock anchor. The first audio
or video frame whose media time reaches the seek target consumes that anchor,
clears the discard window, and reanchors the media clock exactly at the seek
target. The reported-position pin is retained only while such a discard window
is active.

This keeps transport continuity while giving the seek correct presentation
semantics:

1. pre-target decoded frames are dropped;
2. the target is reported while decode reaches it;
3. once target content exists, the clock starts at the target;
4. following frames pace normally instead of entering sustained catch-up.

## Validation

Exact-commit release build passed.

Normal ok.ru playback, clean profile, ~35 seconds:

- zero forward seeks and zero discard arms after startup
- video reached pts 13.81s and audio pts 14.42s after about 15 seconds of playback
- total CPU: 115.8%
- `Script#1`: 16.6%
- llvmpipe threads: about 10% each
- zero panics, GStreamer criticals, or corruption messages

Explicit ok.ru forward seek to 30 seconds:

- one discard window armed at target 30.000
- audio/video frames before target were dropped as intended
- clock anchored once at `target=30.000`, first media time 30.014
- no additional corrective seek storm followed
- total CPU during the post-seek sample: 123.6%
- present frame interval: avg 10.6ms, max 16ms in the shell-only compositor path
- zero panics, criticals, or corruption messages

Progressive direct-video regression validation after the position-pin portion:

- 12 video sample lines
- zero panics/criticals/corruption
- frame interval avg 25.5ms

## Remaining risks

The clock anchor is shared by audio and video and is consumed by whichever
track reaches the target first. That is intentional for audio-only media and
uses the same target either way. The fix does not attempt to redefine the
larger MSE rebase/shift architecture; it only removes the incorrect sustained
catch-up state introduced by forward-passthrough discard windows.

Real-hardware verification remains necessary, especially for the original
ok.ru CPU/lag report and YouTube seek behavior.
