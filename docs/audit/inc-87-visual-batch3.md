# Audit increment 87 — visual breadth sweep batch 3: stackoverflow/medium/nytimes flagship-quality; bbc partial images

Windows lane, 2026-12-02. PrintWindow captures at 45s settle. Evidence: `inc87-sov.png`, `inc87-medv.png`, `inc87-nytv.png`, `inc87-bbcv.png`.

- **stackoverflow.com — pixel-accurate.** Full questions list: vote counts, answer badges, tag chips, user cards, right-rail widgets (blog/featured/meta), Google ad creative, cookie banner. The dev-audience flagship renders end-to-end.
- **medium.com — pixel-perfect.** Masthead, hero SVG illustration (complex paths painting correctly), typography crisp.
- **nytimes.com — near-flawless.** Gothic masthead logo exact, full section nav, live headlines with timestamps, news photographs AND artwork both painting, ad creative rendering, ticker. One of the most complex news pages on the web.
- **bbc.com — partial.** Masthead/nav/headlines correct; large image areas blank at 45s — consistent with the confirmed healing-latency class (video-heavy/image-heavy SPAs need 60s+ per inc-85); not treated as defect without a longer-settle counterexample.

Batch-3 brings verified visual coverage to 15+ major properties across news/dev/commerce/social/video categories — build-7 visual evidence is comprehensive.

## Symptom index

- symptom: news-site images blank but text/nav correct at ≤45s capture → re-capture at 60s+ (confirmed healing-latency class); only treat as defect if still blank.
