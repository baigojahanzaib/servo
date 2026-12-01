# Audit increment 88 — image format matrix: avif decode absent; bbc blank-images is NOT healing latency (correction)

Windows lane, 2026-12-02. Evidence: `inc88-bbc-70s.png`.

## Correction to inc-87: bbc is not the healing-latency class

Re-capture of bbc.com at 70s settle is pixel-identical to the 45s capture — same blank image areas, same partial layout. Images never paint regardless of settle time. The healing-latency attribution was wrong for this site; the blank is persistent and needs a mechanism explanation.

## Image format support matrix — empirically probed

Probe loading test images of each format via `new Image()` with onload/onerror on the tip binary:

| format | result |
|---|---|
| webp | LOADS |
| png | LOADS |
| svg | LOADS |
| **avif** | **ERROR — does not decode** |
| jpeg | inconclusive (test URL unreliable — wikimedia thumb path 404s; retest needed) |

## Mechanism

servo's image `Accept` header is a static legacy string — `image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5` — and the codebase has zero avif references: avif decode is simply absent. Impact: any site that serves avif-only assets, or that feature-detects avif support incorrectly (e.g. assumes `image/*` acceptance implies decode), shows broken images. Whether this explains bbc specifically is UNVERIFIED — bbc's srcset should fall back to webp when avif's type is unrecognized, so the bbc gap may be a different mechanism (lazy-load/IntersectionObserver behavior on above-fold images is the alternate suspect). Catalogued as an open defect either way: avif is the modern default on a growing share of the web (it is the most-efficient mainstream format and heavily used by news/commerce).

Repair direction: the rust `image` crate ecosystem has avif decode via `image-rs`+`ravif`/`libavif` — integration scale is moderate engine work; note the accept-header honesty question parallels the inc-77 canPlayType lesson (if avif can't decode, the wildcard `image/*` invitation is already a lie sites can act on).

## Symptom index

- symptom: site images never paint even at long settle, text/chrome correct → check image formats served; avif decode is absent (this entry). Distinct from healing-latency (which heals by 60s).
- symptom: `<img>`/Image() error on avif URLs → expected: avif unsupported, not a regression.
