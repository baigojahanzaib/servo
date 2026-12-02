# Audit increment 99 — social batch: instagram pixel-perfect; tiktok video playing full-frame in the wild

Windows lane, 2026-12-02. Post-#413 binary, 50s captures. Evidence: `inc99-instagram.png`, `inc99-tiktok.png`.

- **instagram.com — pixel-perfect login.** Photo collage painting, rotating-gradient text element mid-animation (correct dynamic behavior), form controls exact, footer complete.
- **tiktok.com — video playing.** The logged-out landing feed shows a video **playing full-frame with caption overlay mid-playback** — real frames, autoplay chain working in the wild on one of the highest-traffic video properties. Sidebar still skeleton at capture (healing latency class).

This closes the visual verification program at ~22 major properties spanning news/dev/commerce/social/video, all post-srcset-fix, zero regressions. Combined evidence for build 7: crash-free sweeps (21+15 sites), streaming fallbacks validated (hls.js/dash.js/ebay-live/tiktok), responsive images fixed and verified across six independent properties, flagship SPAs rendering correctly.

## Symptom index

- negative: tiktok autoplay video chain verified healthy in the wild — any future tiktok regression is new.
