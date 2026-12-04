# inc-294 — zero-copy video import audit convergence

## Status

Audit converged to two final suspects; discrimination requires one hardware
run with the instrumented candidate2 binary. All VM-extractable evidence is
banked here.

## The ANGLE-invariance argument (the audit's backbone)

ANGLE is the GLES implementation on BOTH the VM (WARP software D3D11) and the
user's RTX machine — the entire GL layer (shader compilation, eglCreateImage
validation, texture-state bookkeeping) executes identical ANGLE code on both.
Therefore every GL/validation-level theory is eliminated a priori: shader
version mismatches, VAO requirements, attribute validation, invented constants
cannot produce hardware-dependent behavior. The divergence can only live in
the D3D11 driver layer beneath ANGLE — real NVIDIA driver behavior that the
WARP software rasterizer tolerates or never exercises.

## Eliminated (verified)

- Invented attribute constants: EGL_D3D11_TEXTURE_PLANE_ANGLE (0x3492) and
  EGL_D3D11_TEXTURE_ARRAY_SLICE_ANGLE (0x3493) are real — their validation
  strings exist inside libGLESv2.dll ("Invalid client buffer texture plane:",
  "Invalid client buffer texture array slice:").
- eglCreateImage target: EGL_D3D11_TEXTURE_ANGLE_IMAGE (0x3484) correct per the
  EGL_ANGLE_image_d3d11_texture extension (present in the dll extension table).
- Share-handle-confusion theory: raw ID3D11Texture2D* import demonstrably works
  (historical VM logs show ZERO-COPY FRAMES FLOWING). The dll's "Failed to open
  share handle" strings belong to the surfman surface path
  (EGL_ANGLE_surface_d3d_texture_2d_share_handle), not image import.
- eglMakeCurrent ordering, destruction-queue drain, sample retention,
  teardown ordering — all verified implemented in build7-era code.
- GL-media wiring age: the import path was default-on-but-dormant in the
  Nov-30 stable build; feather#593 (media_glvideo_enabled unconditional) was
  the activation trigger — already documented in inc-289.

## The two final suspects

1. **Foreign-device frames**: the same-device injection (decoder allocates on
   ANGLE's ID3D11Device) may silently fail on real hardware — gstreamer's
   decoder or pool may ignore the injected device context in some paths.
   Cross-device texture import is precisely the pattern real drivers reject
   or corrupt on while WARP (single software device) cannot even express the
   failure. DISCRIMINATOR: candidate2 logs DEVICE-CHECK same=true|false on
   the first frame.
2. **Decoder-pool array recycling**: NVIDIA hardware decoders allocate output
   as slices of pooled texture arrays; the pool churns as frames free. If any
   import reference outlives the slice's return to the pool — even though the
   sample is retained (which should prevent it) — real drivers surface the
   corruption in-driver. glFinish in candidate1/2 already closes the pure
   async window; persistence of the crash after that points here.

## Instrumentation in the field

- candidate2 (`zerocopy-candidate2-feather-ui.exe` on feather
  v0.0.0-hotfix-test): DEVICE-CHECK device-identity verdict + STAGE-FAIL
  import/blit stage diagnostics + glFinish completion sync + error-path
  cleanup. SERVO_MEDIA_IMPORT=1 arms the path.
- Verdict matrix: same=false -> injection broken -> fix is injection repair
  or keyed-mutex sharing. same=true + crash -> pool recycling, dig the
  slice-lifetime interplay. Stable+FLOWING -> the glFinish/cleanup was
  sufficient, flip default-on.

## Note on the mid-blit overwrite window

The historical comment ("decoder can recycle the source texture while the GPU
reads it mid-blit") is stale: sample retention inside ImportedBuffer pins the
decoder memory for the whole frame lifetime, so recycling during the frame is
already impossible; the glFinish addition covers even the teardown boundary.
