# Audit increment 93 — avif decode integration assessed: blocked on dav1d system packaging, not lane-scale

Windows lane, 2026-12-02. Follow-up to the inc-88 format-matrix finding (avif decode absent).

## Assessment

servo decodes images through the rust `image` crate (workspace dep, features explicitly enumerated: bmp/gif/ico/jpeg/png/webp — avif simply not enabled). Enabling it is NOT the one-line change it first appears:

- image 0.25's avif decode path (`avif-native` feature) requires the `dav1d` crate plus `mp4parse`.
- Empirical build test (minimal crate, windows toolchain): **the dav1d crate does not build the C library itself — it expects a system-provided dav1d via pkg-config** ("you may need to install a package such as dav1d, dav1d-dev or dav1d-devel"). Build fails on windows as-is.

## Verdict

Not lane-scale as a drive-by: it needs a dav1d packaging arc — either vcpkg/conan provisioning or the prebuilt-binary approach this project already uses for mozjs/gstreamer — plus build-pipeline validation so release builds don't break. The path is clear and the payoff is real (avif is the modern default on news/commerce); recommended as a dedicated small arc when dependency-packaging bandwidth exists. Note the accept-header question remains live in the meantime (inc-88): the wildcard `image/*` acceptance invites avif the engine can't decode.

## Symptom index

- symptom: avif images error → expected absent (inc-88); integration blocked on dav1d system packaging (this entry) — do not re-assess as trivial.
