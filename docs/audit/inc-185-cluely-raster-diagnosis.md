# Increment 185 — cluely below-fold blankness: diagnosis closed, it's the raster layer (not content)

## The chain of elimination (all verified on this lane)

The scoreboard's last non-architectural residual — cluely.com renders a perfect
hero but below-fold content stays blank after scroll — is now fully diagnosed by
elimination:

1. **Lazy images**: cluely ships 35 `loading="lazy"` images. Digging there first
   surfaced that servo never implemented image lazy-loading at all — fixed this
   session (servo#593, network-oracle verified). But cluely's images were always
   fetching (eagerly) even pre-fix, so lazy was never the blankness mechanism.
2. **IntersectionObserver**: verified fully working — initial delivery AND
   scroll-triggered delivery both correct (probe: pre-scroll `out`, post-End
   `out|in`). Scroll-reveal triggers are not the mechanism.
3. **Content presence and visibility**: diagnostic userscript probe on the live
   page: **44/44 images fully decoded** (`complete` + `naturalWidth > 0`) and
   **123 visible-styled text elements vs 7 hidden** in the below-fold DOM. The
   content is there, loaded, styled visible — and does not paint.

## Verdict

The blankness is a **raster/paint-layer defect**: content exists, is styled
visible, scroll position visually updates (the chrome shows partial content —
button shapes paint) yet most content — text especially — never reaches the
screen below the initial viewport. This matches the pre-existing "layer-2
raster / self-heals in 15-20s" scoreboard note, but on the release binary it
does not self-heal even after 15s+ waits — the residual is real on release.

## Dig entry points (paint-pipeline territory, likely architectural-scale)

- servo's tiling/compositor invalidation on scroll: which tiles get re-rastered
  when scroll offset changes. The partial paint (shapes yes, text no) suggests
  either per-layer raster ordering or a display-list item class dropped when
  tiles re-rasterize outside the initial viewport.
- The text-vs-shape asymmetry is the strongest lead: text goes through the
  glyph cache/webrender path; if tile invalidation covers some primitive kinds
  and not others, that's the mechanism signature.
- Probe harness that worked: userscript with @match writing DOM/computed-style
  census into document.title — cheap discrimination of content-vs-paint for any
  future blankness report.

## Scoreboard row correction

cluely verdict should read: partial — hero correct; below-fold content fully
present + styled visible but fails to paint (raster-layer defect, dig entry
points in inc-185). NOT lazy-loading, NOT IntersectionObserver — both verified
working (and lazy images now implemented, servo#593).
