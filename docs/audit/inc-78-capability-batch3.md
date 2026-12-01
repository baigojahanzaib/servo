# Audit increment 78 — capability batch 3: cookieStore/ImageBitmap/MediaSession work; WebSocket echo end-to-end

Windows lane, 2026-12-02. Same probe pattern as inc-72 (per-test timeouts, incremental DOM writes), over both file:// and http origins where origin policy matters.

## Results

| API | Verdict |
|---|---|
| cookieStore | **WORKS** — set/get roundtrip over http origin. The file:// rejection ("The operation is insecure") is spec-correct opaque-origin behavior, not a defect — harness lesson: storage-family probes require a real origin |
| MediaSession metadata | **WORKS** at surface level — MediaMetadata settable/readable (platform integration untested) |
| createImageBitmap | **WORKS** — canvas → ImageBitmap roundtrip with correct dimensions. Upgrades the audit's PARTIAL/ABSENT row for the ImageBitmap half |
| ResizeObserver / IntersectionObserver / MutationObserver | present (constructor functions) — the layout-observer triad exists |
| OffscreenCanvas | present |
| WebSocket (wss) | **WORKS end-to-end** — echo roundtrip through TLS (`wss://echo.websocket.org` replied). Corroborates the whatsapp pairing-chain evidence (QR render requires live websocket traffic) |

## Harness lessons banked

- file:// origins confound every storage-family probe (cookieStore here, and by extension anything origin-scoped). `python -m http.server` on localhost is the cheap fix — probe runner variants `a3probe.py` (file) vs `a3probe_http.py` (http) in work/.
- echo.websocket.org is a live public wss echo endpoint — usable for connectivity verification.

## Symptom index

- symptom: cookieStore/storage API rejects "The operation is insecure" in a probe → check the probe page isn't on file:// or an opaque origin before suspecting the implementation.
