# inc-296 — deferred GstPlay dispose critical / YouTube player recreation

## Evidence

Fixed-build YouTube validation for inc-295 (`/home/ubuntu/wltest/inc295-fixed-youtube.log`) showed this sequence:

1. `[playerleak] deferred dispose firing after 2.000311217s`
2. `GStreamer-CRITICAL ... gst_bus_set_flushing: assertion 'GST_IS_BUS (bus)' failed`
3. a new player/presenter generation starts immediately afterward;
4. WebM appends restart at zero, contributing to overlapping/restarted media input.

## Mechanism pin

`queue_deferred_dispose` waits until the glib refcount is one. At that point the one reference is the reaper queue's own `entry.player` clone. The correct action is to drop that reference and let GObject finalization run once. Instead the reaper first invokes `run_dispose()` manually. That is not equivalent to the normal drop-time path: `stop()` has already nulled the pipeline and flushed/dropped the bus, so the extra deferred dispose can touch stale bus state. The observed `GST_IS_BUS` critical occurs exactly at that manual deferred dispose.

This is not a reason to remove the reaper: the deferred queue exists to avoid both use-after-finalize crashes and permanent per-video retention. The fix preserves the refcount gate and deferral, changing only the final release mechanism.

## Fix

When the reaper verifies `ref_count == 1`, drop the queue reference naturally rather than manually calling `run_dispose()`. Natural finalization invokes GObject dispose/finalize exactly once while avoiding the redundant manual dispose ordering.

Validation complete.

Authoritative lifecycle confirmation from GTK GObject documentation: when the reference count reaches zero, both `dispose()` and `finalize()` are invoked automatically. `g_object_run_dispose()` is documented as releasing references to break cycles and as something that should only be called from object-system implementations. Thus a manual dispose immediately before dropping the final reference is redundant and makes dispose run twice; the deferred two-second window gives the partially torn-down pipeline/bus enough time to make the second dispose observably invalid.

Additional quantitative evidence: before the recreation critical, the first player had only 330 accepted video samples at media time 13.76 (~24fps, normal). After recreation, the global sparse sample counter reached 3690 by media time 30.44; even subtracting the first-generation 330, that is roughly 3360 samples over ~16 seconds (~210fps input) while presentation stayed near realtime. Thus the post-recreation/restarted append generation is the dominant excess-decode flood. Whether recreation causes the overlap or merely coincides with a quality/ad transition remains open; the bus critical is still a real correctness defect because it sits exactly on the teardown/recreation boundary.


## Validation

Exact-commit release build, 50s YouTube watch run (`/home/ubuntu/wltest/inc296-youtube.log`):

- deferred disposal still exercised: `[playerleak] deferred dispose firing after 2.000344004s`;
- `gst_bus_set_flushing` critical count: **0** (baseline fixed-build run had the critical immediately after the same deferred-dispose line);
- panics: 0; GStreamer criticals: 0;
- playback continued through a player recreation and eval currentTime advanced to 10.16s in the second generation;
- presentation remained near realtime cadence.

Honest-negative/causal separation: player recreation still occurred even without the bus critical, so the critical was not the root cause of recreation. The restarted/overlapping append flood remains a separate open mechanism (leading suspect: unimplemented WebM `timestampOffset` application, now being dug as inc-297).
