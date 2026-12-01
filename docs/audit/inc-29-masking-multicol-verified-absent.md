# Increment 29 — masking + multicol verified absent (no cheap wins; flags irrelevant)

Empirical verification with dedicated harness:
- **masking**: with `layout_css_masking_enabled` flipped TRUE in shell-new, a linear-gradient `-webkit-mask-image`/`mask-image` over a red box renders IDENTICALLY to the no-mask control — zero paint effect. Confirms the audit's parsing-only verdict: mask properties parse but nothing paints. The feature flag is irrelevant either way; left disabled (matches upstream default).
- **multicol**: `column-count:3` text flows as a single normal-wrapping column — no column layout whatsoever despite `layout_css_columns_enabled=true` (which feather already sets). Confirms parsing-only.

**Impact assessment**: both are real daily-driver-visible gaps — masking is used heavily in modern design systems (fade edges, avatar clipping, scroll-hint gradients) and multicol appears in news/documentation layouts. Neither is a cheap win: each requires real layout/paint implementation in servo, i.e. upstream-scale work. Correctly classified in the audit as absent-implementation, not fixable by flags.

**Sweep status**: the cheap-win verification sweep is now exhausted — no remaining single-flag victories. Everything else in the gap list is implementation-scale.
