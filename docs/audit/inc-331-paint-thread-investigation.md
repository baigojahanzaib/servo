# inc-331 — heap corruption: the async paint-composite investigation arc

## Status: OPEN — levers reduce but don't eliminate; servo+async decisive test running

Follows inc-330. Documents the investigation of `gfx_async_paint_composite` — the strongest
mechanistic lead since victim identification — and its mixed outcome.

## The lead

`gfx_async_paint_composite` defaults FALSE upstream (components/config/prefs.rs:643).
Feather force-enables it (engine.rs) for measured frame-pacing gains. It is
experimental servo-core threading: rasterization/compositing on a dedicated paint thread,
frames crossing to the UI thread as surfman surfaces. Servoshell never runs it — a genuine
feather-specific behavioral delta matching the corruption profile exactly: native-heap victim
(ANGLE/D3D11 driver memory), active from the first frame (2s deaths), timing-sensitive
race-alignment clustering.

## Lever experiments (both harness-verified, era-interleaved)

1. **FEATHER_SYNC_COMPOSITE** (implemented this arc, feather 2c62510): sets the pref false.
   Mechanistic caveat discovered: rendering still happens ON the paint thread with pref off
   (painter.rs:654-658 — the `is_some()` path renders on the paint thread regardless) — only
   the wait serializes. Result: scbat interleaved — ctl 4 corruption deaths vs synccomp 1
   (r29, corruption-coded, lever verified). Partial reduction, no elimination.

2. **FEATHER_NO_PAINTTHREAD** (implemented in painter.rs, servo 3cbf3c5): forces the inline
   fallback — rendering on the main thread, zero cross-thread surface sharing. Result: npbat
   interleaved — ctl 2 corruption deaths in early rounds vs nopaint 0, then nopaint corrupted
   at r17 (3221226356, capture-verified). Again reduction, no elimination.

## Interpretation

Pooled across both batteries: unlevered 6 corruption events vs levered 2 in matched round
counts (~9.4% vs ~3.1% per round). GL threading concurrency appears to be A contributor —
reducing it reduces corruption — but it is not the sole corruptor, or the reduction is
insufficient to close the race window entirely. The dig's repeating pattern holds: every lever
eventually corrupts. Alternatively the true corruptor is elsewhere and the rate fluctuations
are noise — the interleaves can't yet distinguish at these sample sizes.

## The decisive test now running

servoshell supports `--pref gfx_async_paint_composite=true`. sabat triplets
(svdef / svasync / feather positive-control) interleave on github:

- if async-enabled servoshell corrupts while default doesn't: the corruptor is servo-core
  experimental threading, upstream-relevant, and ALL feather integration is exonerated at once
- if async servoshell stays clean while feather corrupts in the same windows: paint threading
  is not sufficient, the corruptor is in feather's own integration or its specific usage
  pattern of shared machinery

## Surfman synchronization notes

surfman 0.14.0 (crates.io dep, not vendored) implements keyed-mutex sync for cross-context
surfaces on Windows (angle/device.rs: AcquireSync/ReleaseSync at :603/:643/:946/:1083) —
the mechanism exists by design. Correctness/completeness of the sync in the paint-thread
handoff path is unverified. The swap-chain structure itself is mutex-locked, but GL-level
completion is a separate concern.

## Measurement state

Era cold since ~12:15 UTC — 18+ all-alive triplets. Era modulation remains the measurement
curse: rapid cycling ignites, but triplet-cycling ignites slowly. All harness infrastructure
now reliable: python taskkill /IM, session-race-fixed killall, capdelta per-round, exit-code
signatures (3221226356/3221225477).
