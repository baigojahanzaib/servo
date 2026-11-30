# Scroll re-raster repro evidence (Linux lane, 2026-12-01 ~04:00 UTC)
Repro: youtube.com/results?search_query=test, scrollY 3392 after wheel-down wave.
- Blank white region in viewport where video cards should be.
- elementsFromPoint(400,500) inside blank: IMG > A > YTD-THUMBNAIL > DIV > YTD-VIDEO-RENDERER — elements present and hit-testable.
- getBoundingClientRect: cards at y=489x281, 785x281 — correct geometry in viewport.
- Thumbnail IMG at y=489: complete=true naturalWidth=720 — FULLY LOADED+DECODED.
- One stray video title text does render mid-blank — partial rasterization.
VERDICT: rasterization/paint failure. NOT loading (images complete), NOT layout (geometry correct), NOT lazy-src (srcs assigned). Text also missing in blank regions — not image-specific. Simple pages scroll fine.
