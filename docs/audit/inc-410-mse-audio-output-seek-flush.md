# inc-410: flush queued output-device audio on forward MSE seeks

## Baseline mechanism

Inc-294 through inc-318 closed the decoded-frame side of forward-seek
passthrough: audio/video frames whose media time is before the target are
dropped before presentation, including late frames that raced the seek. One
bounded residue remained deliberately open: PCM already accepted by the
independent `AudioOutputPipeline` (`appsrc -> audioconvert -> audioresample ->
autoaudiosink`) could continue playing because frame-level drops cannot remove
samples already inside that side pipeline or the audio device queue.

## Implementation

The media-time drain coordinator now retains the output pipeline's `appsrc`
when that side pipeline is created. Arming a large forward-passthrough discard
window immediately sends `FlushStart` followed by `FlushStop(reset_time=true)`
through the output `appsrc` element. This uses the same targeted-flush
mechanism already used for MSE track resequencing, but applies it only to the
independent output pipeline; it does not perturb the fragile decodebin3 media
pipeline that forward passthrough exists to preserve.

The flush is mechanism-level rather than a YouTube workaround: once the user
seek makes pre-target media semantically obsolete, queued output for that media
must be abandoned together with newly decoded pre-target frames.

## Validation

Exact release validation on `/home/ubuntu/wltest/mse-forward-seek-probe.html`
(seek from about three seconds to 15 seconds in a local fragmented-MP4 MSE
stream) produced:

```text
[mse] aout push n=0 in_pts=0.00 media_now=0.09 running=0.00 out=0.00
[mse] audio output seek flush start=true stop=true
[mse] forward-seek discard armed target=15.000 delta=11.911
[mse] forward-seek audio drop-late media_time=3.603
[mse] forward-seek clock anchored target=15.000 first_media_time=15.017
[mse] aout push n=800 in_pts=28.54 media_now=28.04 running=16.89 out=17.39
```

There were zero panics, zero GStreamer criticals, and zero corruption reports.
The `true/true` result proves both flush events were accepted; the subsequent
drop-late line proves a pre-target frame racing the flush was still rejected by
the frame-level guard; the clock anchor and continuing output pushes prove the
seek resumed on the target timeline without breaking output pacing. Because the
VM cannot establish audibility, this does not claim hardware-level silence, but
it validates the exact output-pipeline flush mechanism and post-seek recovery.

Compile validation:
`SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.

## Remaining scope

This scoped increment covers large forward-passthrough MSE seeks, the path that
produced the tape-fast-forward residue. Backward refeed seeks, progressive
non-MSE seeks, and user-perceivable hardware confirmation remain separate
validation/implementation scope. The local VM cannot establish the audible
result; exact validation can only prove the flush events are accepted, playback
continues after the target, and no crash/GStreamer critical follows.
