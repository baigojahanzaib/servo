# Audit increment 334 — bare corrupts, amplification dead, multiprocess verified

2026-12-05. Heap-corruption dig.

## BARE corrupts — the amplification theory is dead

The BARE mega-combo variant — FEATHER_MINIMAL + NO_INJECT + NO_METRICS +
NO_UPDATECHECK + NO_GEO + NO_RESPAWN + PLAIN_PREFS simultaneously — corrupted
capture-coded (0xC0000374 at 2s) in a clean-era hot window. With every
auxiliary thread, service, injection path, and experimental pref disabled,
feather is as thin as it can be while still embedding servo — and it still
corrupts. The quantitative-amplification theory (same latent race, feather
triggers more through auxiliary activity) is dead. Corruption lives in the
core embedding path: process init, servo spawn, GL setup, pipeline creation,
navigation, parse, first paint.

Remaining feather-vs-servoshell deltas after bare: the vectored capture
handler (exonerated as cause — corruption predates it — but never tested as
amplifier), the egui chrome paint loop (separately exonerated), FEATHER_IMGMEM
(env var, eviction can't engage in the 2s window), and binary-layout/allocation
pattern differences. The last is unfalsifiable by levering: the same latent
servo-core offender could write the same wrong bytes in both binaries and only
detonate in feather's heap layout.

## Multiprocess mode verified end-to-end

- Process structure confirmed: `--content-process <ipc-token>` children spawn
  and load github (passive process sampling: total=2 content=1 during mp rounds).
- Rendering confirmed: rotation-paused desktop verification — full rich github
  page rendering with content process live simultaneously. Paint-over-IPC
  works on Windows in practice.
- Corruption: zero events in mp rounds across all hot eras since measurement
  began; content-process crash capture installed (feather 60f7f5f) so
  content corruption would now be capture-visible. Interpretation open:
  IPC timing may close the race window, or the offender requires the
  in-process embedding arrangement. Small sample — durability statistics
  accumulating.

## Strategic fork

The root-cause dig has exonerated every leverable surface. The remaining
root-cause venue is servo-core native debugging with upstream-grade
instrumentation. Meanwhile multiprocess containment — the architecture
mainstream browsers use — is verified working and empirically corruption-free
so far. The pragmatic engineering endgame (mp-as-default) exactly matches the
mission rule "crashes must never kill the app": even if corruption occurs in
a content process, it costs one tab, not the browser.
