# Audit increment 128 — windows lane state v3 (final consolidation)

**Date**: 2026-12-04 (windows session). **Status**: supersedes inc-122 as the consolidated routing reference.

## Window tally (this session, all merged unless noted)

**Features implemented** (3):
1. `clip-path: polygon()` — scanline-rasterized alpha masks through webrender's image-mask path (#443/#444)
2. avif decode — dav1d 1.5.1 built from source on-box, pixels-crate integration (#452/#453)
3. `clip-path: path()` — full spec-complete implementation: bezier flattening, multi-contour winding, exact elliptical arcs (#490 + arc PR merged as part of #495 chain)

**Fixes verified** (5):
1. zero-area degenerate clip polygons (#428/#430)
2. wakelock (prior window carryover)
3. canvas background gradient geometry — css-backgrounds-3 positioning-area (#479)
4. **microsoft.com crash class** — unstyled script-inserted elements skip guards, panic surface proven closed by completeness audit (#522), verified 10/10 stress runs vs 2/3 pre-fix
5. dav1d asm rebuild (perf, feather#726)

**Packaging**: dav1d vendored + gated in NSIS payload (feather#725/#726); rebuild recipe in inc-105 — required for all future builds.

**Verification surface closed**: clip-path full matrix, image formats, streaming libraries, observer/core APIs, modern CSS, canvas/webgl/video paint, editing core, forms, media features, layout features (sticky/flex/grid/fixed/multicol/tables), input pipeline. **79+ wild properties verified** including pixel-perfect x.com, reddit, linkedin, pinterest, netflix landing, twitch live stream playing.

## Open items (routing reference)

| item | class | cost | notes |
|---|---|---|---|
| shape() clip-path | feature | ~200 lines | sole remaining clip-path item; near-zero adoption (Chrome 135+, 2025); stylo parses it; resolution plumbing documented in inc-123 |
| WebGL2 completeness | architectural | multi-session | stripe/github hero class; thin extension surface (inc-120) |
| MSE backward/large-leap seek | architectural | multi-week | assessed closed in inc-126 — qtdemux push-mode, upstream-scale |
| EME surface | architectural/drm | multi-session | netflix-class playback (inc-83) |
| black-composited-layer residual | architectural | multi-session | defect-8 remainder after eliminations |

## Build-7 readiness

Recommend fire — the delta since build 6 is the largest in project history: three features, five fixes (including a top-10-property crash class closed end-to-end), streaming/IDB/crash arcs, and comprehensive verification. Packaging loop closed; the inc-105 rebuild recipe covers the C:/dav1d build-machine dependency.
