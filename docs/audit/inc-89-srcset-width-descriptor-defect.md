# Audit increment 89 — bbc mechanism CONFIRMED: srcset width-descriptor selection broken (responsive images defect class)

Windows lane, 2026-12-02. Evidence: `inc89-srcset-bisect.png` (four-way bisect capture).

## The chain

inc-87/88: bbc images never paint even at 70s — not healing latency. Probe round 1: all 60 bbc images report `complete` + `naturalWidth>0` (loaded, decoded — they are webp). Probe round 2: computed style visible/opacity-1/correctly-sized — the DOM says they should paint. Control: bare webp/png in plain `<img>` paint perfectly — rasterization exonerated.

## Four-way bisect — decisive

| test | result |
|---|---|
| T1 plain `<picture><source srcset="url" type=webp>` | PAINTS |
| T2 `<img>` + object-fit:cover in aspect-ratio box | PAINTS |
| T3 bbc-shape: picture + source srcset=**"url 640w"** + cover + aspect | **BLANK** |
| T4 plain `<img srcset="url 640w" src=...>` | **BLANK** |

The exact discriminator: **width descriptors (`w`) in srcset**. T1's source srcset has a bare URL — paints. T2's img has no srcset — paints. Anything carrying `srcset` with `640w`-style width candidates — blank, including when the `src` fallback is present (spec: srcset takes precedence; a selection yielding zero candidates paints nothing).

## Impact and mechanism

BBC uses width-descriptor srcset for all responsive imagery — confirmed mechanism for the inc-87/88 blank. Responsive images with `w` descriptors are the dominant responsive-image pattern across the modern web (every news/commerce/property site using responsive images); this is a HIGH-SEVERITY spec-compliance defect class, and narrow: the fault is in the img source-size/selection logic (script/dom htmlimageelement + the image-update microtask), not decode/raster. Lane-scale repair candidate — highest-value open item on windows.

## Symptom index

- symptom: responsive images blank on news/commerce sites while same-format bare images paint fine, DOM reports loaded+visible → srcset width-descriptor selection defect (this entry); check `srcset` for `w` descriptors before digging raster.
- negative: webp/png rasterization verified healthy; picture/source bare-URL selection verified working; object-fit verified working.
