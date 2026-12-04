# inc-295: YouTube lag / UI pump stall mechanism dig

## Hardware symptom package

YouTube plays but is very laggy; hoverovers are laggy; homepage is slow. Telemetry: `youtube.com load ms=2162`, watch-page `first_frame ms=359`, memory around 1.1GB RSS, and 34 crash-hang artifacts whose class is UI event pump stall. Windows lane owns hardware verification; Linux lane owns mechanism.

## Initial mechanism leads

1. `spin_event_loop` runs Servo compositor message handling on the Feather UI thread. Existing local instrumentation only logs spins over 100ms; it does not attribute time by message/compositor phase.
2. YouTube is DOM-mutation heavy. Prior audit evidence (`gap-performance.md`) measured DOM mutation 4–8x slower than Chrome; hover reactions and homepage feed updates exercise exactly that path.
3. Video playback generates continuous compositor frames. Present coalescing exists, but every engine wake still enters the UI thread and may compete with input/redraw work.
4. UI-thread stall artifacts prove shell event-loop blockage, not merely slow page script. A fix must either reduce the blocking work or move it off the UI thread; blaming content alone is insufficient.

## Planned evidence order

- reproduce homepage/watch-page behavior locally on Xvfb with timing/stall logs;
- measure whether `[stall] spin_event_loop` correlates with input/hover/video playback;
- inspect thread CPU attribution if available;
- separate DOM/script mutation cost from compositor/shell presentation cost before implementing.

## First mechanism pin: element-attached resequences are dropped into a dead queue

Local YouTube watch-page evidence (`/home/ubuntu/wltest/inc295-youtube-watch.log` and `/home/ubuntu/wltest/inc295-youtube-eval.log`):

- exactly one video element is present, so interleaved multi-element logs do not explain duplicate/resetting media timestamps;
- YouTube appends a mid-stream fresh init: `new-init track=1 ... stream discontinuity`;
- the resequence never reaches the player: `core resequence track=1 — player not yet registered, queueing`, with no later `inject-fire`/`firing queued resequence` even though track bytes keep flowing;
- media output then shows repeated identical video PTS for long runs, audio PTS restarting near zero, presenter counts far above realtime cadence, and adaptive resolution/restart behavior;
- a watch-page thread snapshot showed `Script#1` at 99.9% CPU while the homepage control did not show script saturation.

Code inspection pins the queue loss exactly: `MediaSource::resequence_track` always routes through `MediaSourceCore`, but `push_appended_data` routes through `media_element` whenever an element is attached. In that configuration the core player handle is vacant, so core resequences queue forever and core `push_data` is never the path that would drain them. New-quality/init bytes therefore continue into the old unprepared demuxer stream, violating the discontinuity boundary and producing duplicated/conflicting media timelines. This is a mechanism-level YouTube/ABR defect, not a site workaround.

Implemented fix: route resequences through the attached element player exactly where bytes route; retain core routing only for the playerless worker configuration.


## Correction to the first pin's causal status

`mse_source.rs::resequence_track` is a default no-op unless `SERVO_MSE_CYCLE` is set. Therefore the lost element-attached routing is real for cycle mode but cannot by itself explain the default-mode duplicate-frame flood. It remains a correctness fix, but the causal YouTube-lag mechanism is still open. The next evidence needed is whether normal WebM appends overlap/regress in media time; diagnostic append-range logging has been added for that pin.

## Candidate mechanism fix implemented for validation

Two independent waste mechanisms are now fixed in the working tree:

1. Exact duplicate decoded PTS samples are dropped before frame conversion/audio output. Overlapping MSE generations can emit the same timestamp twice; identical presentation timestamps are never distinct frames. This does not affect high-framerate content because only exact timestamp repeats are removed.
2. Late/catch-up presentation is capped to the documented 8ms presenter floor. Previously the `delta <= 0` path woke after only 1ms, so real GPUs could convert backlog/duplicate bursts into far more than 125 repaints/sec even though software rendering accidentally capped local measurements near 111fps. This is a concrete real-hardware/software-VM divergence matching the hardware-only lag report.

The element-attached resequence routing correction remains in the tree but is not claimed as causal in default mode because default `resequence_track` is a deliberate no-op unless `SERVO_MSE_CYCLE` is enabled. WebM append range logging remains temporarily enabled to test overlap/regression behavior.

## Local fixed-build validation (pre-#743 rebase build)

Release build `/home/ubuntu/wltest/inc295-fixed-youtube.log`, 50s YouTube watch run with eval samples in `/home/ubuntu/wltest/inc295-eval-results2.txt`:

- no panic; one pre-existing-looking GStreamer bus-finalization critical (`gst_bus_set_flushing`) during player recreation;
- first player generation: 117 frames at currentTime 8.35 and 239 at 13.60 (~23fps); later generation held roughly ~26fps (407→536→640 across 10.3s), versus baseline jumps of 323→961 in 5.75s (~111fps);
- playback currentTime continued advancing and buffered ranges grew to 50s;
- sparse video sample PTS repeats were absent in the fixed run, but accepted input sample count still reached ~3690 by 30s, so excessive decode/input duplication is reduced downstream, not eliminated;
- WebM append instrumentation confirmed substantial overlap/regression: 21 of 98 parsed appends began before the previously indexed timecode, especially around player recreation/restart; this remains an open upstream/input-side mechanism;
- the run recreated the player (`presenter gen=0` then `gen=1`) after the bus critical, making some 0-time append restarts cross-player rather than same-player overlap.

Verdict: the presenter burst cap + exact duplicate presentation filtering is a validated partial performance fix. It removes the invisible repaint/main-thread flood locally, but does not yet solve the excess decode/input duplication or player recreation critical. Those remain explicit inc-295 follow-ups.
