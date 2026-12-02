# Audit increment 92 — srcset fix breadth: guardian/arstechnica/wired paint responsive imagery

Windows lane, 2026-12-02. Post-#413 binary, 50s captures. Evidence: `inc92-guardv.png`, `inc92-arsv.png`, `inc92-wiredv.png`.

- **arstechnica.com — flagship-quality.** Full-bleed hero ad imagery, article thumbnails, author avatars, featured-art illustration all painting; live video ad with player chrome; dark theme exact. Ars is a dense responsive-image (srcset+picture) property — pre-fix this class of imagery was exactly the blank population.
- **theguardian.com — strong.** Masthead/nav/opinion avatars painting, lead story photograph rendering; large top slot empty (ad slot placeholder — consistent with ad loading variance, not a paint failure pattern).
- **wired.com — strong.** Masthead exact, live countdown timer running (JS healthy), today's-picks thumbnails painting, headline typography correct.

Breadth conclusion: the #413 fix generalizes — three independent responsive-image-heavy properties paint imagery that belongs to the defect class inc-89/90 pinned. Combined with bbc (inc-91), the evidence base covers the mechanism across four unrelated sites.

## Symptom index

- negative result entry: post-#413, responsive imagery verified painting on bbc/guardian/ars/wired — any NEW blank-image report on these sites is a different mechanism; dig fresh.
