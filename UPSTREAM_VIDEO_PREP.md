# Upstream contribution series prep — "video pipeline correctness" (drafts ready)

## Patch 1: the blocked-state deadly embrace (htmlmediaelement.rs)
**Upstream bug (verified byte-identical in upstream/main update_media_state):**
player control keyed off `is_potentially_playing()`, which per spec EXCLUDES a
media element "blocked" for data (readyState <= HAVE_CURRENT_DATA). Blocked-for-data
is precisely when the pipeline must keep pulling — pausing the backend there deadlocks
stream startup: no data flows because the pipeline is paused; the pipeline stays paused
because no data flows. Invisible upstream because upstream lacks MSE and fast progressive
preroll usually escapes the timing window. Any slow-starting stream hits it.

**The fix (feather-engine, verified end-to-end):** key pipeline control off playback
*intent* instead: `!paused && !ended && error.is_none()` — play when intended and not
playing; pause when not intended and playing. Blocked state governs event firing
(waiting/canplay) per spec, never pipeline state — matching Chromium/Firefox, where
starvation surfaces as waiting events, never pipeline pauses.

**Evidence package:** deterministic repro — synthetic fmp4 MSE trickle-feed stalls
100% pre-fix at frame 2 (pipeline PLAYING 0.26s → servo pauses it 0.63s inside the
play() path itself, backtrace-proven) vs continuous 630+ frames post-fix. Raw
appsrc→decodebin3 C harness plays identical bytes perfectly (control: bytes/decoder
fine). x11grab visual verification: 0.0% pixel motion pre-fix, 14.5%/10s post-fix
with zero input events.

## Patch 2: video frame generation (painter.rs)
**Upstream bug (verified identical in upstream/main):** in `update_images`, video
texture updates are added to the webrender transaction but `generate_frame()` runs
only for canvas async-delayer cases — plain video frames reach webrender but nothing
composites them until an unrelated trigger (input/layout damage). On a JS-free
autoplay-loop page there is literally no frame-generation path.

**The fix (two commits):** generate frames for content-bearing image updates;
refined to epoch-less updates only — canvas updates carry epochs and belong to the
frame delayer's atomic batching. Frame-storm analysis: generate_frame only queues
into the txn, presentation stays vsync-bound — decoder-rate generation matches
Chromium's decoder-driven model.

**Evidence:** instrumented probe — 442 generate_frame firings in 15s zero-input
probe of a 30fps page = exactly decode rate; screenshots differ across zero-input
intervals.

## Contribution notes
- Both are independent, small, single-purpose patches — upstream-friendly shape.
- The repro harnesses (synthetic fmp4 fragments, C gst topology controls, x11grab
  visual verification) are significant evidence artifacts — include as test notes.
- Suggested order: frame-generation first (simpler, obviously correct), then the
  deadly embrace (needs the mechanism writeup to be believed).
- Watch upstream review for: whether they prefer gating in update_media_state vs
  the spec note about blocked elements; the frame-gen patch touches compositor
  throttling policy — expect questions about frame storms (answer prepared).
