# inc-294: forward MSE seek passthrough must discard pre-target media

## Hardware symptom

YouTube seek audio plays tape-recorder-fast-forward style instead of jumping to the target. This is distinct from backward-seek refeed correctness.

## Mechanism hypothesis

Forward MSE seeks intentionally use passthrough (`forward-seek passthrough ... no reset`) because decodebin3 cannot tolerate live flushing. No generation boundary exists for those seeks: in-flight downstream audio/video frames whose media time is before the seek target continue through the normal sink paths. If the seek path or presenter discontinuity logic has advanced the media clock, those frames are late and `AudioOutputPipeline::push` intentionally stamps late frames for immediate play with only ~1ms monotonic spacing. That exactly produces compressed tape-fast-forward audio. Even when the clock is not advanced, the skipped-over content can continue playing at realtime, which is still incorrect seek semantics.

Fixture confirmation before the fix (`/home/ubuntu/wltest/inc294-prefit15.log`): a 120s local fmp4 MSE stream playing at t=3.05 was seeked to t=15. The script and backend both chose forward passthrough (`script-side forward-seek passthrough`, `forward-seek passthrough ... no reset`). Decode then flowed continuously through the skipped interval: audio samples advanced 4.33, 6.46, 8.60, 10.73, 12.86, 14.99 before crossing the target; `aout push` shows those pre-target frames being sent to output rather than dropped. Video samples likewise marched 3.83 through 15.08. This confirms the mechanism pin exactly: passthrough preserves transport continuity but lacks skip semantics at the sinks.

## Intended mechanism fix

Keep non-destructive forward passthrough for pipeline transport, but give it seek semantics at the sink boundary:

1. record the forward seek target as a discard-until media-time threshold;
2. drop decoded audio/video samples before that threshold before they enter the presenter stash or audio output;
3. clear the threshold when a backward reset/refeed seek starts;
4. keep dropping cheap: in particular drop video before pixel conversion and drop audio before clock waiting/output-pipeline pushing;
5. preserve tiny live-player catch-up corrections (sub-second) as continuous playback, because dropping there would create holes and the passthrough path exists specifically for those corrections.

This is not a YouTube/site workaround: it is the correct interpretation of a forward seek in a continuous push-mode MSE pipeline when destructive flushing is impossible.

## Implementation and exact-commit validation

Implemented in `components/media/backends/gstreamer/player.rs`:

- `MseDrainState` now carries a forward-passthrough discard-until media-time threshold;
- forward seeks more than 0.5s ahead arm the threshold and clear already-stashed video frames;
- backward reset/refeed seeks clear the threshold;
- audio samples below the target are consumed and dropped before clock waiting or output-pipeline pushing;
- video samples below the target are consumed and dropped before pixel conversion or presenter stashing.

Validation build: `cargo check` passed and release build completed in `/home/ubuntu/wltest/inc294-release-build.log`.

Exact local fixture (`/home/ubuntu/wltest/mse-forward-seek-probe.html`, 120s fragmented MP4 with audio+video):

- pre-fix `/home/ubuntu/wltest/inc294-prefit15.log`: after seeking 3.05→15, pre-target audio/video samples flowed continuously through the skipped interval and audio output pushes included in_pts 4.33, 8.60, 12.86 before the target;
- fixed `/home/ubuntu/wltest/inc294-fixed15.log`: `forward-seek discard armed target=15.000`; audio drops progress through media_time 3.625→14.270 and video drops through 11.625+; the first logged post-seek audio output push is `in_pts=15.72`, after the target; post-target playback continues through at least in_pts 28.52 with no panic or GStreamer critical.

The drop path intentionally lets decode chew through the skipped interval at decode speed. This cannot be as instantaneous as Chrome's random-access discard/refetch because the push-mode pipeline has no byte random access without reset, but it removes the audible/visible tape-fast-forward behavior and preserves the non-destructive passthrough transport design.

Remaining honest caveat: audio already inside the small output-device queue at the instant of seeking is not retroactively flushed. That residue is bounded sub-second-ish by the output queue; the unbounded compressed fast-forward class is what this increment removes. Position reporting during the decode-chew window remains part of the broader inverted-position/clock architecture and is not claimed fixed here.
