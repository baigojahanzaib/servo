# Audit increment 120 — WebGL2 capability inventory (stripe dig terminus)

**Date**: 2026-12-03 (windows session). **Status**: capability surface catalogued — the stripe dig's terminal artifact.

## Inventory (webgl2, windows release binary)

- Extensions exposed: **4 total** (thin — Chrome exposes dozens)
- EXT_color_buffer_float: yes; OES_texture_float_linear: yes
- EXT_texture_filter_anisotropic: **NO**; WEBGL_compressed_texture_s3tc: **NO**; EXT_float_blend: **NO**
- (WEBGL_depth_texture/OES_element_index_uint absent as extensions but core in webgl2 — not meaningful gaps)
- MAX_TEXTURE_SIZE 16384, MAX_VARYING_VECTORS 30, MAX_VERTEX_UNIFORM_VECTORS 4096, MAX_FRAGMENT_UNIFORM_VECTORS 1024, MAX_SAMPLES 16

## Dig terminus summary (defect-8 / stripe black region, full chain inc-115→120)

1. stripe hero wave = WebGL2 canvas in transformed container
2. WebGL-in-transformed-container compositing: WORKS (eliminated)
3. Basic WebGL2 clear/paint: WORKS (eliminated)
4. Blend modes/filter compositing: pixel-perfect (eliminated)
5. Remaining: shader-compile or advanced-feature failure inside stripe's specific wave shader — requires console-level shader error analysis or webgl implementation-completeness work. The thin extension surface (4 total) is a catalogued capability gap regardless of whether it explains stripe specifically.

**Verdict: architectural, webgl-implementation-completeness class.** Not lane-scale; catalogued with full elimination chain so any future dig starts at the terminus rather than re-treading.
