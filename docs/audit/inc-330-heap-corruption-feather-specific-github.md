# inc-330 — heap corruption: feather-specific on github; corruption window = first seconds; MINIMAL exonerated

## Status: OPEN — corruptor is in feather's integration layer even on real content; remaining surface is architectural

Follows inc-328/329. This increment documents the 2026-12-05 morning measurement series that
produced four independent verdicts and broke several measurement curses.

## Verdict 1 — corruption reproduces in the FIRST 1-2 SECONDS of process life

In hot windows, feather dies 1-2s after launch, mid-initial-load: logs end silently during
parallel CSS parse/networking bursts, no panic, no error. Detection is not a steady-state
slow-cooker event; the corruption window opens with the first parallel allocation burst.
Rounds that survive the first seconds survive the full 30s window.

## Verdict 2 — feather-specific even on github (servoshell comparison, apples-to-apples)

Interleaved hot-window rounds, exit-code detection:

- r7: feather exit=3221226356 (0xC0000374 heap corruption) — servo rc=1
- r26: feather exit=3221225477 (0xC0000005 corruption-family AV) — servo rc=1
- across ~15 interleaved rounds spanning hot windows, servoshell NEVER produced a corruption
  exit code. Unhandled corruption in handler-less servoshell would exit with the raw exception
  code; it never did. The capture file grows only during feather rounds.
- The earlier servoshell-clean verdict (about:blank) is therefore confirmed on real content:
  the corruptor lives in feather's integration, not servo/ANGLE/mozjs core.

Caveat documented honestly: servoshell died rc=1 in many battery rounds — never corruption
codes. rc=1 is not a crash signature; those deaths are servoshell/harness-environment noise
(likely windowing/cycling artifacts — manual servo launches outside the battery survive
concurrently). They do not corrupt the verdict because corruption detection is by exception
code, not by death.

## Verdict 3 — FEATHER_MINIMAL exonerated (startup services not required)

r5-minimal died exit=3221226356 + capture-verified with `[bisect] minimal shell mode`
confirmed in-log. Session restore, startup favicon/history loads, autosave, and the UI
watchdog are NOT required for corruption.

## Verdict 4 — respawn-churn NOT required

The every-8s webview respawn loop (inc-328) is inactive in current conditions (PainterId
(0,1) only, all rounds) yet corruption reproduces. Churn is a hot-era correlate, not the
corruptor. The FEATHER_NO_RESPAWN lever never engaged in any round (zero suppression events).

## Era behavior — minutes-scale clustering, ignition by cycling

- Era flips within minutes: white-hot 10:26-10:29 (10/10 rounds died <2s, both variants),
  cold by 10:31. Hot again 10:52-10:55, flickering after.
- Rapid back-to-back launch cycling IGNITES corruption in cold eras (2 hits in 10 cycles
  when single probes had read zero for 2h). Era modulation is at least partly
  load-cycle-driven, not purely external. Hypothesis: cycling churns system memory/scheduler
  state until the race alignment becomes favorable; alignment then persists while system
  state drifts slowly (minutes-scale clustering).
- Lockstep artifact discovered: ultra-fast triplet cycling (3 launches/min) degrades the
  environment until ALL binaries die at 2s in lockstep rc=1 — measurement noise, not
  corruption. Round cadence must stay moderate.

## Surviving suspect surface (after all exonerations)

Everything leverable is exonerated: gl_media EGL FFI, egui painting, metrics, glplayer,
bytecode encode/decode/offthread-compile, sqlite cache, JIT, GC timing, layout serialization,
startup services, churn. What remains is architectural — present in every configuration:

1. **Cross-context GL consumption**: feather composites servo webview output into its own
   wgpu/egui frame — textures produced in servo's GL context, consumed in another. NO_EGUIPAINT
   only stopped the consumption paint, not production. This cross-context synchronization is
   the deepest integration difference from servoshell and is active from the first frame.
2. **The winit/egui event-loop integration**: servo events pump inside feather's own loop.
3. **mozjs embedding concurrency rules**: possible violation independent of any lever —
   e.g. runtime access from threads mozjs doesn't expect (the inc-304 external analysis
   flagged this as a key question).
4. **Native C++ memory management in servo-core machinery that only feather's usage pattern
   exercises** (mimalloc isolation proved the corrupted heap is native; the rust side is
   exonerated as the heap owner).

## Measurement knowledge banked

- exit code 3221226356 = 0xC0000374 and 3221225477 = 0xC0000005 are direct corruption
  signatures — no capture file needed.
- rc=1 is ambiguous (capture-handler exit path in feather; servoshell noise) — never use as
  corruption evidence alone.
- python subprocess taskkill needs `/IM` `/F` (single slashes — no msys translation).
- bash one-shot backgrounded execs die silently — persistent shell_id sessions only.
- concurrent batteries invalidate each other; the capture file must not be deleted by
  watchers mid-battery.
- capture handler does not exit(1) itself — the rc=1-on-corruption mechanism is unresolved
  but empirically consistent.
