# inc-101 — windows lane state: everything verified, open arcs costed

Date: 2026-12-02. Lane: windows. Purpose: single-page routing reference — what is
closed with evidence, what is open with cost, for the build-7 decision and lane assignment.

## Closed this era (all verified on release binaries, evidence in the cited increments)

| item | result | evidence |
|---|---|---|
| srcset responsive images blank | FIXED servo#413 — cache-hit metadata loss | inc-89/90/91, wild-verified inc-92/94/98/99 |
| zero-area clip-path visible artifact | FIXED servo#428+#430 — degenerate-bbox clips all | inc-96/97/100 |
| dash.js hard crash | FIXED servo#401 — appendWindowEnd unrestricted-double | inc-82 |
| HLS suppressed fallback | FIXED servo#396 — canPlayType lie | inc-79 wild playback |
| IDB indexes nonexistent | FIXED — full vertical slice #335/#347/#353 | 12/12 e2e + migration |
| module stencil wedge | CLOSED — was FFI ABI mismatch all along, ungated #357 | inc-52/55 regression sweep |
| autoplay defect-7 | CLOSED stale — all chains work | inc-75 |
| whatsapp DB error | CLOSED — legacy corruption, not current defect | inc-70 |
| visually-hidden CSS | exonerated | inc-85 |
| icon fonts | exonerated (ligature+PUA) | inc-95 |
| streaming libs | hls.js/dash.js play; shaka structurally blocked | inc-83/84/86 |

## Open arcs with cost estimates

| arc | cost | impact |
|---|---|---|
| general polygon/path clip-path | FEATURE-SCALE: mask-based clips in webrender display-list path, multi-session | decorative clipping increasingly common in editorial design (inc-97) |
| avif decode | PACKAGING-BLOCKED: dav1d system lib (prebuilt like mozjs/gstreamer), then small glue | broken images on news/commerce where avif is default (inc-88/93) |
| MSE backward seek | ARCHITECTURAL: demuxer/pipeline discontinuity, engine-concurrency class | youtube-class seeking (feather inc-10/12) |
| black-paint defect-8 | ARCHITECTURAL: presentation/rasterization layer | youtube empty-feed-class |
| EME surface completion | DRM-ADJACENT, excluded class | shaka-player (inc-83) |

## Harness lessons banked this era

1. cargo check does not verify engine compiles — full release build only (inc-100).
2. Probe hygiene: kill-verify zombies, unique devtools ports, wall-clock-bounded reads,
   delete session.json pre-boot, unique USERNAME per probe.
3. Video SPAs need 60s+ settle for captures (healing latency, inc-85).
4. Library-targeted probes find crash classes site sweeps miss (inc-82).

## Build-7 recommendation

Strong fire candidate — case in feather#719 (merged). Delta since build 6 includes the
srcset fix (the visual transformation), the crash pair, IDB arc, streaming fallbacks,
stencil perf, wakelock. Visual verification spans ~22 major properties with zero crashes.
