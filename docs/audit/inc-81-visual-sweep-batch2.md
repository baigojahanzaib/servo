# Audit increment 81 — visual sweep batch 2: linkedin pixel-perfect (former crash site), cnn/ebay healthy

Windows lane, 2026-12-02. PrintWindow captures on tip. Evidence: `inc81-cnn.png`, `inc81-ebay.png`, `inc81-linkedin.png`.

- **linkedin.com — pixel-perfect.** Full login wall: hero illustration, auth buttons, nav icons, footer pills. This is the site that panicked 5x and segfaulted the browser before servo#287 — the crash-fix proof rendered visible.
- **cnn.com — chrome fully healthy.** Nav/masthead, ad creative, article cards with imagery all paint. The CNN Headlines player shows CNN's own "Couldn't Play Content (1K-0000)" error surface — exactly the catalogued live-never-source defect (MSE-architecture family, inc-56), now visually confirmed as a graceful site-level error rather than a crash or hang. Correct failure shape.
- **ebay.com — near-perfect.** Full nav, hero carousel, eBay Live cards with LIVE badges. One minor cosmetic deviation catalogued: the "Skip to main content" accessibility link visibly overlaps the top nav strip — normally visually-hidden until keyboard-focused; suggests a visually-hidden CSS pattern (clip/absolute-offscreen) not applying. Cosmetic-narrow.

Visual coverage for build 7 now spans nine major properties across both batches plus inc-70/71 — all consistent with or better than the documented catalog.
