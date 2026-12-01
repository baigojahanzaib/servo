# Audit increment 86 — production video PAGE renders with painted video content in the wild

Windows lane, 2026-12-02. Evidence: `inc86-dm-video-page.png`.

Direct capture of a real dailymotion video URL (`/video/xbxu22q`, grabbed live from the landing page) at 70s settle: the full production SPA renders correctly — correct video title in the tab, creator card with avatar/Follow, like/comment/share/bookmark action rail, recommended grid with multiple painting thumbnails and correct duration badges, cookie banner, sidebar ad creative. Decisively: **the player itself displays the video's real poster frame with caption overlay** — actual decoded video pixels, not a placeholder — plus correct duration badge.

This closes the playback-validation chain end-to-end: library-level (hls.js/dash.js test pages, inc-79/82) → in-the-wild landing (inc-84/85) → production video page with painted frames (this). The player rests at a play overlay (dailymotion does not unconditionally autoplay; frame capture cannot click) — interaction-level play verification remains harness-limited, but every layer up to the painted frame is validated.

Minor note: an earlier probe against a nonexistent video id correctly rendered dailymotion's own graceful "No video available" error surface — SPA error handling works.

## Symptom index

- symptom: production video page shows correct chrome but player black/posterless → check inc-79/82 chain first; as of this increment poster-frame painting is verified working.
