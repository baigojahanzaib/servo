# inc-315: GL video compositor-surface promotion — refuted locally

Status: **implementation reverted; no code PR**. Exact same-fixture A/B validation shows compositor-surface promotion is a local CPU regression under Servo's current Linux `compositor_kind: Draw` path.

## Hypothesis

Linux GL zero-copy video reaches layout as a plain BGRA `ImageFragment`, not as planar YUV, so the pre-existing `PREFER_COMPOSITOR_SURFACE` logic (`fragment.yuv_uv_key.is_some()`) did not apply to it. The hypothesis was that explicitly promoting GL video would avoid picture-cache tile invalidation/rasterization and reduce video playback CPU.

## Implementation tested

The tested branch added:

- `ImageFragment::is_video` and precise `external_image` metadata plumbed from `MediaFrame` through `VideoInfo`;
- `PREFER_COMPOSITOR_SURFACE` for all video fragments >=64x64;
- `SUPPORTS_EXTERNAL_COMPOSITOR_SURFACE` only when `MediaFrame` was backed by `SerializableImageData::External`.

Compile validation passed (`cargo check -p servo --lib`) and the release build visibly composited video with zero panic/critical/corruption.

## Exact A/B result

Fixture: `http://127.0.0.1:9421/present-test-nocontrols.html` on Xvfb `:99`, 640x360 autoplaying muted H264, `gl-zero-copy`, llvmpipe. The inc315 binary was saved as `/home/ubuntu/wltest/feather-ui-inc315`; the control binary as `/home/ubuntu/wltest/feather-ui-inc315-control`. Both runs sampled `/proc/<pid>/task/*/stat` for 5 seconds after 8 seconds of playback.

| binary | run | total CPU | llvmpipe total approx. | paint thread |
|---|---:|---:|---:|---:|
| inc315 promotion | 1 | 105.4% | ~93% | 0.8% |
| control no promotion | 1 | 88.2% | ~77% | 0.6% |
| inc315 promotion | 2 | 104.6% | 93.2% | 0.6% |
| control no promotion | 2 | 87.0% | 75.0% | 0.4% |

The regression is repeatable: promotion costs about **17.6% additional total CPU** (~18-20% relative), concentrated in llvmpipe rasterization. Present cadence was equivalent and correct in both builds (steady-state avg ~27.9-28.1ms for 30fps video). Video visibility was correct in both builds. Logs had zero panic/critical/corruption matches.

Artifacts:

- inc315 screenshot: `/home/ubuntu/wltest/inc315-final.png`
- control screenshot: `/home/ubuntu/wltest/inc315-control.png`
- inc315 CPU/logs: `/home/ubuntu/wltest/inc315-final-cpu.txt`, `/home/ubuntu/wltest/inc315-final-run.log`, `/home/ubuntu/wltest/inc315-final2-cpu.txt`
- control CPU/logs: `/home/ubuntu/wltest/inc315-control-cpu.txt`, `/home/ubuntu/wltest/inc315-control-run.log`, `/home/ubuntu/wltest/inc315-control2-cpu.txt`

## Interpretation

The hypothesis is **refuted for current Linux Servo**. In the local configuration WebRender logs `compositor_kind: Draw`; RGB compositor surfaces are still drawn as content, so promotion does not become a zero-copy hardware overlay. It appears to add an extra external-surface composite pass rather than removing enough picture-cache work to pay for itself. The measurement does not prove whether tile invalidation was reduced; it proves the end-to-end CPU outcome is worse either way.

This does not rule out a benefit on a future native/layer compositor that can consume `SUPPORTS_EXTERNAL_COMPOSITOR_SURFACE` directly. That is a separate hardware/backend experiment, not a justified Linux default today.

## Follow-ups

- Do not reintroduce broad GL-video compositor-surface promotion without same-fixture A/B evidence on the target compositor/backend.
- More promising Linux media follow-ups remain external-image fence synchronization, direct hardware-backend validation, residual present-cadence attribution, and memory attribution.
