# inc-332 — injection + experimental prefs exonerated; noise-mode analysis; unified-theory candidate

2026-12-05. Heap-corruption dig continuation. Documents the verdicts of the
injection and experimental-pref lever experiments, the noise-mode measurement
analysis, and the surviving theory space.

## Verdicts (capture/coded-verified, noise-era measurement)

1. **Content injection exonerated**: FEATHER_NO_INJECT (gates cosmetic CSS +
   core compat/cred/autofill script bundle + userscript bundle — all
   UserContentManager injection) corrupted 4/43 rounds (3× coded 3221226356,
   1× capture+17KB). Injection is NOT required for corruption.
2. **Experimental prefs exonerated**: FEATHER_PLAIN_PREFS (all ~35
   experimental dom_/layout_/accessibility pref families at upstream defaults)
   corrupted 3/41 rounds in the same era as interleaved controls. The entire
   experimental-pref surface is NOT required.
3. Combined with prior exonerations, every configurational surface is now
   closed: injection, experimental prefs, GL media EGL FFI, egui painting,
   metrics sampler, sqlite http cache, startup services (MINIMAL), async
   paint-composite threading, paint thread itself, GC incremental timing,
   JIT, offthread compile, bytecode cache encode/decode, respawn churn,
   rust-allocator ownership, layout threading, fonts.

## Architecture collapse

servoshell headed renders into `window_rendering_context.offscreen_context()`
and composites through egui exactly like feather (headed_window.rs:188) —
the offscreen+egui+winit embedding architecture is SHARED, not feather-specific.
The feather/servoshell delta is much thinner than assumed when the dig began.

## Noise-mode analysis

- Noise mode: environmental state where ALL browser processes (servo+feather,
  headed+headless, blank+github) exit rc=1 silently at 1-2s. Persists at rest,
  independent of measurement activity once entered.
- procdump-proven: noise deaths are NOT crashes (zero dumps across deaths) —
  processes are exiting, not excepting.
- Not panics either (panic hook prints; logs end silently).
- Leading interpretation: servo-core thread deaths hitting both browsers;
  servoshell exits when its webview closes, feather recovers/respawns and
  continues — consistent with the respawn-loop observation and with
  corruption developing only in the surviving (feather) process.
- Corruption detection remains valid in noise eras via capture-file growth
  (feather vectored handler) and corruption-coded exits.

## Unified-theory candidate

Servoshell-clean may be partly a measurement artifact: servo exits fast in
hostile eras and never survives into the corruption window. Holes: in
pre-noise hot eras servoshell ran alive15 in matched triplets while feather
corrupted alongside — full-strength survival artifact is ruled out, but
partial contributions can't be. servoshell hard_fail defaults FALSE (same as
feather) — panic behavior is identical in both browsers; the difference is
what happens AFTER a thread dies (exit vs recover).

## Surviving suspect surfaces

1. Crash-recovery machinery (hard_fail=false engaged in both browsers but
   only feather exercises recovery because only feather keeps the process
   alive — FEATHER_HARDFAIL test in flight).
2. GC scalar tunings (150/600MB high-frequency triggers, 1GB js_mem_max vs
   upstream defaults) — env-leverable, queued.
3. Feather's event-loop waker design + egui chrome complexity.
4. Session-history cap and other scalar prefs.

## Methodology notes for future digs

- Era management: corruption occurs in minutes-scale hot eras; rapid
  back-to-back cycling ignites corruption in cold eras (mechanism: systemic
  timing degradation, not cross-process state — heaps are per-process).
- Ignition bursts double as environment degraders — measurement must pace.
- Never run manual probes concurrent with batteries (taskkill /IM kills them).
- Capture-file growth is the corruption ground truth for feather;
  corruption-coded exits (3221226356=0xC0000374, 3221225477) for both.
- rc=1 is noise-contaminated in both browsers and is never evidence alone.
