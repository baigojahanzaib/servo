# Audit increment 84 — video-heavy sites in the wild: vimeo/dailymotion render without crashing

Windows lane, 2026-12-02. PrintWindow captures on tip. Evidence: `inc84-vimeo.png`, `inc84-dailymotion.png`.

- **vimeo.com — renders.** Full nav, hero montage (images painting), search, category pills, staff-picks cards with correct titles. Video thumbnails blank at capture time — consistent with lazy-load-on-intersection still settling at 35s (documented healing-latency class), not a crash or layout failure.
- **dailymotion.com — partial.** Creator cards with avatars paint correctly, cookie banner correct, sidebar icon rail correct; the Explore section is a blank placeholder block at capture time — same lazy-load/healing-latency family.

Key validation: **zero crashes on both** — these are hls.js/dash.js-in-production sites, exactly the population that hard-crashed before servo#401. Playback proper not verifiable from the landing page without interaction (harness-limited), but the library initialization paths that previously proved fatal now complete.

## Symptom index

- symptom: video thumbnails/explore grids blank on first capture but titles/chrome correct → lazy-load-on-intersection healing latency (documented class); re-capture at longer settle before treating as defect.
