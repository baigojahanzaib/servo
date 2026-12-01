# Audit increment 71 — build-7 visual regression sweep: twitch flawless, github correct-modulo-defect-8, youtube standard empty-feed

Windows lane, 2026-12-02. First visual-verification sweep on the tip binary using the PrintWindow capture harness (`work/vishot.py`, now self-cleaning pre-boot). Screenshot evidence in-tree: `inc71-twitch.png`, `inc71-github.png`, `inc71-youtube.png`.

## Results

**twitch.tv — flagship PASS.** Full chrome: live-channel sidebar with viewer counts, search, auth buttons, cookie-consent banner, ad creatives — and the hero carousel live stream is **actually playing**: a real gameplay frame with the streamer's webcam overlay visible, LIVE badge painted. This is the strongest end-to-end evidence yet for the MSE playback chain in production shape (video decode + texture handoff working in the twitch hero context). Note the interesting contrast with defect-8: twitch's hero video paints fine — consistent with the defect-8 bracket (failure is specific to github's blend-mode stacking-context/texture-pressure combination, not general video compositing).

**github.com — PASS modulo documented defect-8.** Landing renders fully: nav, hero typography, email signup form, copilot download button, mona mascot image. The bottom hero region is black — this is defect-8 exactly as bracketed in servo#286 (video texture fails to rasterize in the complex stacking context; documented known-limitation, cosmetic, single-site-family). No regression vs prior state.

**youtube.com — shell correct, feed empty by youtube's own design.** Search bar, sign-in, logo, menu all render. Content area shows youtube's standard signed-out empty-feed state ("Try searching to get started — start watching videos to help us build a feed"). This is youtube's own first-run experience for a profile-less/cookieless session, not a rendering failure — text renders correctly, layout correct. Youtube playback proper was previously verified by direct video URL navigation.

## Build-7 assessment contribution

No visual regressions found on tip across the three highest-traffic video/media properties in the target set. Combined with the 15/15 crash sweep (inc-55) and the whatsapp clean-profile verification (inc-70), the visual evidence supports the build-7 readiness assessment (feather#681). Residual known visuals are all documented: defect-8 (github hero black), cluely below-fold residual black video rect (inc-57), CNN live never-source (MSE architectural class).

## Harness note

`work/vishot.py` pre-boot kill-verify loop had a syntax error on first deployment (import-line splice artifact) — fixed and verified in this very sweep. The harness now reliably produces four captures across three boots in a single unattended run (~8 minutes total).
