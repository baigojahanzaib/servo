# Audit increment 80 — visual breadth sweep: wikipedia/reddit/amazon all flawless on tip

Windows lane, 2026-12-02. PrintWindow captures on the tip binary (post-wakelock/HLS fixes). Evidence in-tree: `inc80-wikipedia.png`, `inc80-reddit.png`, `inc80-amazon.png`.

## Results

- **wikipedia.org — pixel-perfect.** Globe logo, multilingual language links (Japanese/Arabic/CJK glyphs all correct — complex-text path healthy), search box, and the donation overlay fully rendered with correct typography and layout.
- **reddit.com — full logged-out feed.** Real post images loading in-feed, popular-communities sidebar with subreddit icons, signup panel, carousel controls, footer. Matches the scoreboard's mac-lane verdict exactly.
- **amazon.com — flawless.** Full chrome, location/search/account bar, complete nav strip, all promotional cards with rich imagery, product carousels with price imagery, holiday creative — nothing missing or misrendered in the viewport.

## Significance for build 7

These are three of the heaviest-traffic content/commerce properties in the target set, all rendering at a quality bar indistinguishable from a mainstream browser in the captured viewport. Combined with inc-71 (twitch/github/youtube) and inc-70 (whatsapp QR), visual verification now covers the six most important daily-driver site families — all healthy on tip. The visual harness (`work/vishot.py` — PrintWindow capture working around the locked console) has made this class of evidence cheap: ~90 seconds per site unattended.

## Residual known-visual catalog (unchanged, all documented)

defect-8 github hero black rectangle (cosmetic, bracketed); cluely residual black video rect (cosmetic); bg-clip:text solid block (inc-73); CNN live never-source (MSE-architecture); HLS native playback (inc-77 — mitigated by hls.js fallback, inc-79 visually proven).
