# Audit increment 35 — probe round 5: workers, wasm features, streams, capabilities

Date: 2026-12-01. Method: promise/roundtrip probe harness (probe5.html) rendered
as text on localhost; results read from screenshot. Empirical, not assumed.

## Functional verdicts (tested, not just presence)

| API | verdict | evidence |
|---|---|---|
| WebAssembly SIMD | **ABSENT** | `WebAssembly.validate` of a minimal v128 module returns false — SIMD opcodes rejected |
| Worker type:module | IMPLEMENTED | `new Worker(url, {type:"module"})` constructs without throwing |
| Worker blob-URL | IMPLEMENTED end-to-end | blob worker posts 'alive' back to main thread |
| structuredClone | IMPLEMENTED functional | deep clone of nested object with Date roundtrips correctly |
| CompressionStream gzip | IMPLEMENTED functional | write+close+read pipeline yields data |
| MediaCapabilities.decodingInfo | IMPLEMENTED functional | avc1.42E01E 720p → supported=true smooth=true |

## Presence matrix

**Present**: OffscreenCanvas, createImageBitmap, CompressionStream,
DecompressionStream, TextEncoderStream, Atomics, SharedArrayBuffer,
BigInt64Array, FinalizationRegistry, WeakRef, customElements,
mediaCapabilities, MediaSource, SourceBuffer, requestMediaKeySystemAccess
(EME skeleton — consistent with earlier verdict), fullscreen API,
usb/serial/hid (empty shells per inc-31 — presence is misleading,
feature-detection hazard).

**Absent**: speechSynthesis, SpeechRecognition, WebXR, bluetooth,
picture-in-picture, EyeDropper, window-controls-overlay, virtualKeyboard,
contacts manager, content-index, IdleDetector, ink, launchQueue.

## Daily-driver impact ranking of this round's findings

1. **wasm-simd ABSENT — moderate impact.** SIMD-less wasm runs (scalar
   fallback paths exist in most compiled artifacts), but wasm-heavy apps
   compiled with simd128-only intrinsics fail validation entirely.
   Verified in prior rounds that threads/atomics DO work — so the wasm
   gap is specifically SIMD (+ possibly relaxed-simd), not the
   concurrency surface. SpiderMonkey supports SIMD — this is likely a
   compile-time feature flag in the mozjs build config, a potential
   cheap-win candidate worth one dig cycle.
2. **speechSynthesis ABSENT — low-moderate.** Reading-aloud features and
   some accessibility tooling break, but rarely load-bearing for site
   function. Chrome implements via platform TTS — servo has no backend.
3. **picture-in-picture ABSENT — low-moderate.** PiP buttons on video
   players dead-end. Requires shell-level window management — cross-lane
   feature, not engine-only.
4. **usb/serial/hid empty shells — feature-detection hazard** (restated
   from inc-31): sites detecting `navigator.usb` may take broken device
   paths. Better than throwing but worse than absent for sites that
   assume presence means function.

## Correction note

The MediaCapabilities probe returning supported=true smooth=true for
720p avc1 contradicts a naive reading of "media support is thin" — the
capability-reporting layer is implemented and answers correctly for
feather's actual decode capabilities (gstreamer-backed h264 plays
fine — youtube/reddit verified end-to-end). The media gap is in
MSE-seek architecture and EME completion, not baseline playback.
