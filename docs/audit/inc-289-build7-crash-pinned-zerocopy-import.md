# inc-289 — build7 hardware crash PINNED: windows zero-copy video import

## Status

Culprit CONFIRMED by on-hardware A/B/C testing. Hotfix release
v0.1.0-alpha-build7-hotfix1 in the pipeline. Dig into the exact lifetime bug
continues as a follow-up.

## Verdict chain

On the user's RTX 3060 laptop (detached-process harness, deterministic):

| binary | result |
|---|---|
| build7 | crashes in libGLESv2.dll at fault offset 0x1e4a6a, 10-25s after launch, every launch |
| hotfixA (image-eviction chain reverted) | same crash, ~45s |
| hotfixB (A + display-list dedup reverted) | same crash, ~45s |
| **hotfixC (windows zero-copy video import force-disabled)** | **STABLE 150s+ and counting, zero crash events** |
| Nov-30 alpha control | stable, and shows ZERO video-import log lines |

The image-eviction chain (servo #671/#674/#676) and display-list dedup (#666)
are exonerated. The windows zero-copy video import path is the culprit.

## The regression trigger is NOT in servo — it is feather#593

`a62fb8f shell: media_glvideo_enabled unconditional` is absent from the Nov-30
feather commit (11b3952a) and present in build7. The servo-side import machinery
was already default-on in Nov-30 but dormant: without the glvideo pref the
glplayer thread never spawns and the import chain never activates. The shell
pref flip woke the chain. Note: build6 was never hardware-tested; the
"build6-stable" assumption was unfounded all along.

## Why the VM never caught it

On the VM's WARP software D3D11 device the interop blit NEVER fails
(single-device, no real driver), so the blit-failure recovery path never
executes in testing. On real NVIDIA hardware the log shows the death sequence:

```
[video-import] ACTIVATED: windows zero-copy import path live
[video-import] injection: same-device context built
[video-import] PATH: D3D11 frame extracted — zero-copy import ENGAGED
[video-import] PATH: conversion blit FAILED — frame cpu-fallback (import or GL error)
<process dies>
```

## Prior art — the bug audit already exists

FEATHER_MEMORY.md sec-audit-windows-d3d11 catalogued 5 stacked fatal bugs in
this path (GL calls before eglMakeCurrent, eglCreatePbufferFromClientBuffer
FFI ABI mismatch — instant 0xC0000005, GLES2/GLES3 shader mismatch,
main-context theft on fallback, unbounded VRAM leak) plus the surface-lifetime
(P0-2) and keyed-mutex/cross-device (P0-3) gaps. #166 fixed P0-2/P0-3 via
same-device injection; the destruction-queue drain exists in build7, so the
VRAM leak appears fixed. The live defect is therefore in the remainder: the
blit-failure recovery path or residual sync/lifetime holes, executing ONLY on
real drivers.

## The hotfix

`enabled = false` hardcoded at the windows RenderImport construction gate
(branch devin/hotfix-test-zerocopy-off, one commit on c8086deb23f). Video
playback is preserved: the CPU NV12 path is the proven fallback — frames are
copied rather than shared. Cost: extra CPU copies on video, benefit: the
browser does not crash.

## Follow-ups (not blocking)

1. Dig the exact death mechanism in the blit-failure recovery path — candidate:
   partial-import state cleanup ordering (release_from_texture before/after
   plane texture deletion, EGL image teardown on error paths).
2. The proper fix should restore opt-in testability: revert the hard-disable
   to `.unwrap_or(false)` once the dig needs a live patient on real hardware
   (SERVO_MEDIA_IMPORT=1 re-enables; build7 itself also serves as the patient).
3. Symptom-index entry: death inside libGLESv2 at a fixed offset seconds after
   launch WITH any video-import log lines → suspect the import path first,
   test SERVO_MEDIA_IMPORT=0 before any other archaeology.
