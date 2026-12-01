# Audit increment 72 — capability batch verification: CacheStorage/BroadcastChannel/WebCrypto functional; WakeLock promise never settles (real defect)

Windows lane, 2026-12-02. Empirical probe page (`work/idbtest/audit2.html`) with per-test promise timeouts — the timeout pattern itself is diagnostic: a promise that neither resolves nor rejects within 4s is a hang defect, distinct from an API-absent gap.

## Results (all empirically verified in the release binary)

| API | Audit row | Empirical verdict |
|---|---|---|
| CacheStorage | PARTIAL (P1) | **WORKS** — open/put/match/text roundtrip returns stored body. Storage backend functional in main thread; SW-integration coverage per inc-69 |
| WakeLock | PARTIAL (P3) | **DEFECT** — API object present, but `navigator.wakeLock.request("screen")` **never settles** (neither resolve nor reject in 4s). A no-support environment should produce a rejection; a hung promise wedges every site that awaits it before continuing setup |
| MediaDevices.enumerateDevices | PARTIAL (P2) | **WORKS** — resolves with count=0 on this camera/mic-less VM, which is correct behavior; enumeration machinery functional. getUserMedia itself untestable without hardware |
| Fullscreen | PARTIAL (P1) | surface present — `requestFullscreen` function exists, `document.fullscreenEnabled === true`. Actual transition untested (needs input interaction, harness-blocked) |
| AudioWorklet | PARTIAL (P3) | confirmed absent (`AudioWorkletNode` undefined) — matches audit |
| PaintWorklet | PARTIAL (P3) | present (`CSS.paintWorklet`) — matches audit |
| BroadcastChannel | (uncatalogued) | **WORKS** — cross-instance echo roundtrip within one document |
| WebCrypto AES-GCM | (uncatalogued) | **WORKS** — generateKey resolves a valid key |

## The WakeLock defect

`wakeLock.request()` hanging is worse than the API being absent: sites that `await` it in their setup chain (video players commonly do, to keep the screen on during playback) stall their continuation forever. Rejection would be spec-correct in unsupported environments — the promise must settle. Suspect location: the wake-lock request round-trips through the constellation to the embedder; if the embedder never responds (feather shell doesn't implement the system wake-lock callback, or servo's embedding default doesn't answer), the script-side promise pends forever. Dig is the natural next item: if the missing piece is a default-response shim in servo core, the fix is lane-scale.

## Harness note

The probe-page pattern (per-test `Promise.race` timeouts + incremental DOM writes + completion marker in `document.title`) is now the standard capability-verification shape — resilient to exactly the hang defects it detects. First version without per-test timeouts produced zero data when the first hanging promise wedged the chain; the rewrite is what surfaced the WakeLock verdict.

## Symptom index

- symptom: a site stalls mid-setup with no error, last network/DOM activity normal → suspect: an awaited platform promise that never settles (WakeLock confirmed in this class; check the site's awaits against this table's never-settles entries).
