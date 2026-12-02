# Audit increment 122 — windows lane state v2 (supersedes inc-101)

**Date**: 2026-12-03 (windows session). **Status**: consolidated routing reference.

## What this window delivered (2026-12-02 → 12-03)

**Features implemented**:
1. `clip-path: polygon()` — layout-side scanline rasterization through webrender's image-mask path (#437/#443). Verified exact incl. concave stars. Matrix closed except `path()`/`shape()` (inc-113).
2. avif decode — dav1d 1.5.1 built from source on-box, image-crate avif-native, pixels integration (#452). Packaging loop closed: vendored asm-enabled dll with fail-closed gate (feather#725/#726 merged).

**Verified fixes**:
3. Zero-area degenerate clip-path (#428/#430) — ebay artifact eliminated.
4. WakeLock auto-grant (feather#699) — promise never-settles → granted.
5. Canvas background gradient geometry (#476 open) — css-backgrounds-3 positioning-area violation fixed; verified exact gradient progression + empty-body total-failure case closed.

**Verification surface** (all on release binaries): 20+ major properties visual, full image-format matrix, modern CSS (:has/container-queries/@supports/nesting/layers), observer APIs, 19/19 core API surface incl SharedWorker+SharedArrayBuffer, canvas/webgl/video paint, blend modes pixel-perfect, streaming libraries (hls.js/dash.js play), form controls, media features, contenteditable core.

## Open arcs (all architectural, multi-session)

| arc | state | entry point |
|---|---|---|
| webgl2 completeness | extension surface thin (4 exts); stripe+github hero black-region class bottoms out here | dig terminus inc-120 |
| black-composited-layer | defect-8 residual after 5 eliminations | inc-111/115/119 chain |
| MSE backward seek | documented rewrite | docs/mse-seek-analysis.md |
| EME surface | vestigial scaffolding; shaka blocked | inc-83 |
| `path()` clip-path | infrastructure in place, needs SVG bezier flattening ~250 lines | inc-103/104 |

## Build 7 readiness

Largest verified delta since project start. Packaging loop closed (dav1d asm vendored). Everything verified on release binaries. **Recommend fire.** inc-105 recipe required if VM rebuilt (C:/dav1d + nasm in PATH).
