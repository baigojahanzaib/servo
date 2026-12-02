# inc-106 — image format matrix fully verified post-avif

Date: 2026-12-02. Lane: windows. Probe: local-file format matrix (avif/webp/png/jpg),
natural dimension readback through the DOM.

## Results (fresh release binary)

| format | result |
|---|---|
| avif | LOADED — 768x512 correct intrinsic dimensions |
| webp | LOADED — 550x368 |
| png | LOADED — 512x512 |
| jpg | LOADED — 172x178 |

The avif integration carries correct metadata (naturalWidth/Height — the dimension
channel the srcset fix #413 depends on) and zero regression on existing formats.
Visual decode correctness was captured in the inc-105 verification.

## Harness note

Two remote test URLs in earlier probes were bad (404 / html-error-page) — the
avif:ERROR in the first imgfmt run was a dead link-u sample URL, and test.jpg was a
wikimedia html error page. Format-matrix probes must use local known-good files.
