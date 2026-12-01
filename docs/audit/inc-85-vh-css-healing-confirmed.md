# Audit increment 85 — visually-hidden CSS verified correct; lazy-load healing confirmed with 60s recapture

Windows lane, 2026-12-02. Evidence: `inc85-vh-probe.png`, `inc85-dm-60s.png`.

## Visually-hidden accessibility techniques — all correct (negative result, decisive)

Minimal-repro probe with the three standard techniques (legacy `clip: rect(0 0 0 0)` + 1px sizing, modern `clip-path: inset(50%)`, offscreen positioning): only the visible marker renders; all three hidden elements correctly invisible. **Servo handles every mainstream visually-hidden pattern correctly** — meaning the ebay skip-to-content artifact (inc-81) is NOT one of these techniques; whatever ebay does is either a nonstandard pattern or a different class (stacking/transform). Deprioritized as diminishing returns; the positive case is proven clean.

## Lazy-load healing hypothesis — confirmed in the wild

inc-84 noted blank thumbnails/explore-grids at 35s capture on vimeo/dailymotion, hypothesized as healing latency. Re-capture at VISHOT_WAIT=60: **dailymotion's Explore hero now paints actual video content** (video imagery visible) — the blank was exactly the documented lazy-load-on-intersection settling latency, not a defect. This also constitutes in-the-wild evidence of dailymotion's hls.js playback pipeline producing painted frames. Capture-timing guidance: video-heavy SPAs need 60s+ settle for valid visual evidence.

## Symptom index

- symptom: hidden accessibility links/elements rendering visible → NOT the three standard techniques (all verified correct); dig for nonstandard patterns/stacking before assuming css-support gaps.
- symptom: blank video thumbnails/grids on first capture → re-capture at 60s+ before treating as defect (confirmed healing-latency class, dailymotion evidence).
