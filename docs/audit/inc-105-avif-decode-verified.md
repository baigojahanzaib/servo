# inc-105 — avif decode implemented + verified; dav1d packaging recipe

Date: 2026-12-02. Lane: windows. Status: arc CLOSED pending merge.

## What ships

avif images decode and paint. Verified on a release binary: the kodim avif test image
(full-color photographic content) renders correctly in a served page. Before this arc
avif never decoded at all — zero support in the tree.

## dav1d packaging recipe (the inc-93 blocker, solved)

1. `python -m pip install meson` (ninja/clang-cl/pkg-config already on box)
2. Download dav1d 1.5.1 source tarball from code.videolan.org
3. Native file: `c='clang-cl', cpp='clang-cl', ar='llvm-lib'`
4. `python -m mesonbuild.mesonmain setup build dav1d-1.5.1 --native-file native.ini -Denable_asm=false -Denable_tools=false -Denable_examples=false -Denable_tests=false --buildtype release --prefix C:/dav1d` then compile + install (~3 minutes total)
5. `PKG_CONFIG_PATH` must PREPEND `C:\dav1d\lib\pkgconfig` — gstreamer ships a
   dav1d.pc for 1.1.0 which shadows otherwise (and is below the dav1d-sys 1.3.0 floor)
6. Runtime: `C:\dav1d\bin\dav1d.dll` must sit beside feather-ui.exe.
   **Installer packaging follow-up: bundle dav1d.dll in NSIS for build 7+.**

Assembly disabled (`enable_asm=false`) because nasm is absent — decode is C-path,
correct but slower. Installing nasm + rebuilding with asm is a cheap perf follow-up.

## Integration surface (beyond the feature flag)

- `image` crate: only `avif-native` decodes (dav1d); `avif`/ravif is encode-only.
- servo's pixels crate needed: ftyp/brand sniffing in detect_image_format, a new
  GenericImageDecoder::Avif variant with delegation at 8+ match sites.

## Symptom index update

- symptom: avif images never decode -> FIXED (this arc): dav1d 1.5.1 packaging +
  avif-native feature + pixels integration. Runtime dll packaging open for installer.
