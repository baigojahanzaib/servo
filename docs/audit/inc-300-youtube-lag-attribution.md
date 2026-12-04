# inc-300 — YouTube lag attribution after MSE overlap fixes

## Prior fixed amplifiers

- #746 suppressed exact duplicate MSE appends.
- #747 added byte-precise overlap handling.
- #749 extended the overlap byte-tail horizon to 2MiB and eliminated the remaining measured Big Buck Bunny matroska corruption locally.

## Append-completion hypothesis: refuted

A corrected persistent probe (`/home/ubuntu/wltest/inc299-count-results.txt`) instrumented the actual YouTube navigation rather than the pre-navigation window. Counts matched exactly:

- first sample: append/updatestart/update/updateend = 198/198/198/198;
- later sample: 589/589/589/589;
- zero appendBuffer throws and zero error events.

Therefore YouTube retransmission is not caused by missing or starved MSE completion events, nor by synchronous `appendBuffer` failures. The probe correction matters: Feather re-injects `/tmp/feather-eval-persist.js` per navigation, so earlier custom probes copied only to `/tmp/feather-eval.js` did not survive navigation and their missing stats were not evidence.

## Script/main-thread profile

`FEATHER_SCRIPTPROF=1` Big Buck run: `/home/ubuntu/wltest/inc300-scriptprof-youtube.log`.

The profiler snapshots are cumulative. ScriptEvent total rose from roughly 995ms in the first snapshot to only ~1606ms by the final snapshot; ScriptTimerEvent rose from ~366ms to ~724ms. Layout cumulative incremental work was ~237ms and network event handling ~136ms. There are real startup bursts (max ScriptEvent ~351ms, max timer ~127ms), but steady-state playback script cost is low after the MSE fixes.

## Thread-level CPU attribution

`/home/ubuntu/wltest/inc300-threadcpu.txt`, sampled for eight seconds during steady playback:

- eight llvmpipe rasterizer threads: ~17.5–17.8% CPU each (~140% total);
- feather-ui main/UI thread: ~7.1%;
- Script#1: ~2.1%;
- PaintThreadPain: ~1.8%;
- media multiqueue/video queue threads: roughly 1–3%;
- zero matroska corruption in that run; 476 contained-overlap skips and only 36 exact duplicates.

## Conclusion

The decode/input amplification arc is fixed locally: overlap handling prevents demux corruption and normalizes decode/input behavior. Remaining local CPU is dominated by llvmpipe software rasterization, which is a VM artifact and must not be generalized to real hardware. Append completion/event delivery is refuted as the retransmission mechanism.

Real-hardware YouTube lag now needs hardware verification. If it persists after #746/#747/#749, the next mechanism dig should be render/present/video-upload path and shell compositing, not MSE append completion or script saturation. Startup script bursts remain a separate possible homepage/hover responsiveness issue, but steady playback is not script-bound in local evidence.
