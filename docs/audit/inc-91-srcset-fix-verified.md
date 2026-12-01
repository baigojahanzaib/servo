# Audit increment 91 — srcset cache-hit fix verified end-to-end: bisect repro fully paints; bbc photographs render

Windows lane, 2026-12-02. Evidence: `inc91-bisect-fixed.png` (post-fix bisect), `inc91-bbc-fixed.png` (post-fix bbc.com). Compare `inc89-srcset-bisect.png` and `inc88-bbc-70s.png`.

## Verification of the servo#413 fix

- **Bisect repro**: pre-fix T3+T4 blank → post-fix **all four configurations paint** (plain picture, object-fit, bbc-shape picture+srcset-640w, plain img srcset-640w).
- **In the wild**: bbc.com — blank at every settle time pre-fix (inc-87/88) → **photographs now painting** (hero image, portrait stories) at 60s capture.

## Causal chain, final

1. srcset/picture images load through the environment-change reaction.
2. Environment reactions re-fire as layout resolves source sizes; the re-selection often hits the now-cached URL.
3. The cache-hit arm discarded the cached image data and promoted a metadata-less empty request (spec step-15 violation).
4. The img lost intrinsic dimensions → auto-height boxes collapsed to zero → blank render despite successful decode.
5. Fix: populate the pending request from the cache entry before promotion — one arm, mechanical, spec-aligned.

Impact: responsive images are the dominant image pattern across the modern web (news, commerce, docs). This was the highest-severity correct-rendering defect known on windows after the crash era — every image-heavy site benefits; bbc is the flagship witness. Recommended for the build-7 notes as a headline fix alongside the crash pair and the IDB arc.

## Symptom index

- CLOSED: blank responsive images / bbc images never paint / naturalWidth 300x150 on decoded images → was the cache-hit metadata-loss defect, fixed in servo#413, verified here.
