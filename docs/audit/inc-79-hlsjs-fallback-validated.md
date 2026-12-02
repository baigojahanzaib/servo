# Audit increment 79 — HLS plays end-to-end through the hls.js fallback path: the inc-77 premise validated

Windows lane, 2026-12-02. Direct empirical validation of the chain the inc-77 canPlayType fix was designed to enable.

## Result

**HLS playback works in feather through hls.js+MSE.** Probe: `work/idbtest/hlsjs.html` (hls.js from CDN + mux.dev public test stream), fresh release binary:

- `Hls.isSupported()` = true
- `canPlayType('application/vnd.apple.mpegurl')` = `""` — the inc-77 fix live in production shape
- manifest **parsed** — critically, hls.js fetches playlists/segments through servo's XHR/fetch stack, which is entirely unaffected by the servosrc pipeline-URI problem (that defect is specific to the gst playback path, not network APIs)
- `play()` promise **resolved**
- final state after 15s: **paused=false, currentTime=14.5, readyState=4, error=none** — playing.

hls.js emitted recoverable noise en route (`bufferFullError` — benign buffer saturation; `bufferAppendNoProgress`/`bufferSeekOverHole` — consistent with the catalogued MSE seek-family quirks) yet playback advanced continuously. For live-edge content — the dominant HLS use case — the near-playhead MSE path that twitch already proves is the operative one.

Visual proof: `inc79-hls-playing.png` � Big Buck Bunny frames painting inside native video controls (00:42/10:35 on the progress bar) in the feather chrome.

## Why this matters

HLS is the dominant adaptive-streaming format on the web. Before inc-77+79: every HLS page either errored (native path always broken) or, worse, sites *detected* phantom native support and never even tried their working fallback. After: sites take the hls.js path automatically — zero per-site work needed, this is exactly the mechanism-level shape the workflow rules demand. Combined with twitch's native-MSE playback, the effective video-site coverage of the browser materially expands in build 7.

## Symptom index

- symptom: hls.js playback advances despite `bufferFullError`/`bufferAppendNoProgress` events in the log → those are recoverable/non-fatal in practice; check `video.error` and `currentTime` progression before treating buffer events as failures.
