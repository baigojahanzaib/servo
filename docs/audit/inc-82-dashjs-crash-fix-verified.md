# Audit increment 82 — dash.js crash fixed and verified: DASH plays end-to-end with pixels

Windows lane, 2026-12-02. Visual verification of servo#401 on the fresh release binary. Evidence: `inc82-dashjs-playing.png`.

## Before → after

- **Before**: any dash.js page hard-crashed servo — `panic at script_bindings/num.rs:30: Finite<T> doesn't encapsulate unrestricted value` — because reading `sourceBuffer.appendWindowEnd` (which every MSE player library does during initialization) hit `Finite::wrap(f64::INFINITY)`, a guaranteed panic from an IDL/spec type mismatch.
- **After**: the same probe page fully operates — dash.js initializes, `PLAYING` event fires, playback advances (`ct=15.5`, readyState 4, zero element errors, duration 635s correct), and the capture shows Big Buck Bunny frames painting inside native controls at 00:47/10:35.

## Significance

This closes both adaptive-streaming fallback paths with visual proof in one cycle:

1. **hls.js** — verified in inc-79 (pixels painting).
2. **dash.js** — verified here (pixels painting), after removing the hard crash that made every dash.js site fatal.

The MSE-player-library ecosystem (hls.js/dash.js/shaka-family — the standard playback layer of most professional video sites) now fundamentally operates in feather. This was the highest-severity crash class found in the visual-verification era: a guaranteed panic triggered by bog-standard library initialization, invisible to all previous sweeps because none of them exercised an MSE player library directly. Harness lesson: site sweeps sample what sites happen to do; library-targeted probes (test pages exercising the standard libraries directly) surface defects real sites only hit probabilistically.

## Symptom index

- symptom: `Finite<T> doesn't encapsulate unrestricted value` panic anywhere → an IDL/spec finite-vs-unrestricted mismatch with a `Finite::wrap` of a potentially-non-finite value. sweep status: appendWindowEnd was the only `wrap(INFINITY)` in the dom tree (verified by grep); MediaSource.duration already correctly unrestricted. If new instances appear, the fix shape is the type-level correction, never a wrap suppression.
