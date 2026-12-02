# Increment 200 — worklets surface: paint module loading works, painting does not composite; audio absent

## Probe matrix (release, title-channel + pixel verification)

| surface | result |
|---|---|
| `CSS.paintWorklet` | present |
| `paintWorklet.addModule('same-origin-file.js')` | RESOLVES — module loading infrastructure works |
| `addModule(blobURL)` | rejects AbortError — blob-url-in-worklet unsupported (minor; rare pattern) |
| `background-image: paint(registered)` actual rendering | **ZERO painted output** — module loads, paint callback output never reaches the composite |
| `AudioWorklet` / `AudioWorkletNode` | ABSENT (undefined) — matches audit note |
| `AudioContext` | present |

## Verdict

Paint worklet is HALF-WIRED: the worklet module pipeline (loading, evaluation,
registerPaint acceptance) functions, but the painter's output never reaches
the display list / composite. Sites using paint worklets (fancy border/
background effects in some design systems) degrade to no-background — usually
cosmetic, not breaking. The precise break point (paint callback never invoked
vs invoked-but-not-composited) is the dig entry; the half-wired state means
the fix is completing a pipeline rather than building one — potentially
lane-scale, unprioritized since real-site usage is rare.

AudioWorklet absent entirely — webaudio-dependent synthesis apps (rare,
specialized) degrade.

## Table update

Worklets row stands as PARTIAL with sharpened detail: module loading verified
working, render compositing broken; AudioWorklet confirmed absent.
