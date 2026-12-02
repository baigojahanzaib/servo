# inc-107 — feature implementation window: two CSS/media features landed in one session

Date: 2026-12-02. Lane: windows. Status: consolidation for build-7 decision.

## What landed this window (all verified on release binaries)

| feature | PRs | verification |
|---|---|---|
| clip-path: polygon() | servo#437+#443 (recording + rasterizer) | exact triangle silhouettes px+percent, degenerate correct, ebay zero-regression |
| zero-area degenerate clip | servo#428+#430 | ebay skip-link artifact eliminated in the wild |
| avif decode | servo#452, packaging feather#718 | kodim photographic avif paints; full format matrix green |
| format matrix | servo#457 | avif/webp/png/jpg correct intrinsic dimensions |

## Correction chains worth remembering

- inc-103's premise was wrong: webrender does NOT rasterize polygon clips — the final
  design rasterizes in layout through the working image-mask path (~115 lines).
- avif was "packaging-blocked" — the block dissolved to a 3-minute dav1d build once
  the toolchain was actually attempted. Lesson: packaging blocks deserve one real
  attempt before being written off as blocked.

## Build-7 delta update

The feather#719 case (crash pair, IDB arc, streaming, stencil perf, wakelock, srcset
transformation) now additionally includes TWO new feature implementations. The visual
delta vs build 6 is the largest since the project started.

## Open follow-ups (cost-ranked)

1. feather#718 merge — REQUIRED for build 7 avif (version skew otherwise)
2. nasm install + dav1d asm rebuild — cheap perf for avif decode
3. HiDPI/AA polygon raster refinement — low priority polish
4. path()/shape() clip-path — LOW frequency in production CSS; infrastructure in place
   (multi-contour scanline fill extension + bezier flattening ~250 lines) but deferred
5. blueprint capture: C:/dav1d build dependency must survive VM rebuilds
