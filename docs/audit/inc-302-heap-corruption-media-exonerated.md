# inc-302 — heap corruption: media exonerated, load-dependent native race

## Status: OPEN — media fully exonerated; corruption is a load-dependent race in native machinery

Follows inc-300/301. This increment documents the four-lever elimination arc that exonerated
every media-side theory and the final reframe.

## The elimination arc (all era-controlled, hot-era verified)

1. **Teardown dead** (inc-300): zero dispose/finalize events ever — nothing is destroyed.
2. **Construction-concurrency dead**: serializing all pipeline construction process-wide
   changes nothing — deaths 6/6 vs 6/6 interleaved.
3. **Streaming dead**: with verified `FEATHER_MEDIA_NOSTREAM` rounds (no uri — no servosrc,
   no decodebin, no preroll, zero data flow) deaths persist at control rate.
4. **Pipeline construction dead**: with verified `FEATHER_MEDIA_NOPLAYBIN` rounds (zero gst
   objects constructed at all) deaths persist at control rate.
5. **Cell-race candidates insufficient**: `paused`/`can_resume` atomic conversion — 8/8 deaths.
   Probe serialization (`RenderImport::new` outside setup mutex) — 8/8 deaths.
6. **Video elements dead**: github repo pages (no video) die at the same rate as the homepage
   in the hot era. Same 0xc0000374 signature across both (103 extended captures).

## Reframe

Corruption is a load-dependent race in non-media native (system-heap, C/C++) machinery.
Media construction was only ever a load contributor: the original media-required bisect was
real but correlational — media pushes concurrent native-heap churn past the corruption
threshold. In the maximally hot current era, github-scale page load alone suffices.

## Suspect set

System-heap natives under concurrent load: mozjs GC/parse, sqlite cache/storage writes,
ANGLE/D3D compositor allocations, TLS. Capture victim statistics (style threads, sqlite
frames, TLS teardown) read as the suspect set itself — detection lands on the busiest
heap-touching threads.

## Next-phase experiments (banked in detail)

- Proper CPU-affinity reduction retest (first attempt harness-flawed)
- Single-factor load reduction: sqlite cache, parallelism prefs
- Heap isolation per subsystem (shell-only build) — converts corruption into attributable AVs
