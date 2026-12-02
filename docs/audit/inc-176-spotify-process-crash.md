# Audit Increment 176 — open.spotify.com whole-process access violation

## Defect

open.spotify.com (the Spotify web player) crashes the **entire browser
process** with exit code 3221225477 (0xC0000005 — access violation). No crash
page, no containment — the prime directive ("crashes must never kill the
app") is violated on a top-50 global property.

## Evidence

- Reproducibility: 2 of 3 runs crash within ~30 seconds of navigation
  (racy, not deterministic — consistent with the project's race-class
  defects). The surviving run continues loading normally.
- Scoping: www.spotify.com (marketing site, same platform, no player) does
  NOT crash — still running after 30s. The crash is specific to the player
  application.
- The log tail before death shows normal resource loading completing —
  the web-player JS bundle (web-player.*.js, several MB) finishes loading,
  then the process dies during subsequent execution. No panic message, no
  servo crash-handler output — a native access violation, not a Rust panic
  (the crash handler never fires, which is why containment fails).

## Prime suspects

The player uniquely exercises, in rough probability order:

1. **EME/media-keys path** — Spotify playback is DRM-gated (Widevine).
   Even before playback, the player probes `requestMediaKeySystemAccess`.
   Servo's EME surface is known-incomplete; a null/unimplemented path hit
   with unexpected object states is a classic AV source in native glue.
2. **Audio output pipeline** — the player initializes audio feeding early.
3. **mozjs under heavy JIT load** — the bundle is large and the crash timing
   is consistent with JIT compilation kicking in; racy AVs in JITed code or
   GC are the hardest class but not excludable.

## Why containment failed

Servo's crash containment (crash page per tab) catches Rust panics in content
processes. A native access violation in the wrong thread (or in the main/
compositor/media process) takes the whole process down before any handler
can run. This defect therefore has TWO separable work items:
(a) fix the AV itself, (b) close the containment gap so AV-class crashes in
content threads can never kill the shell — the architectural lesson.

## Dig plan for the fix session

1. Run with a debugger attached (cdb/windbg is available on windows) —
   one AV crash gives the exact faulting thread + stack. This is the single
   highest-value step: a native AV stack pinpoints the subsystem immediately.
   Command shape: `cdb -g -o feather-ui.exe` with FEATHER_START_URL set.
2. Probe `requestMediaKeySystemAccess` behaviour via devtools on a control
   page — does the EME entry point exist, and what does it return/do?
3. If EME implicated: examine the media-keys implementation for unimplemented
   paths reachable from JS that hit native code (GStreamer/plugin glue).
4. Containment audit (item b) independent of the root cause.

## Significance

Highest-priority open defect in the windows lane: reproducible whole-process
crash on a top-50 property, prime-directive violation, racy (worse than
deterministic for user trust). Session-scale dig with a clear first step
(debugger stack capture).
