# WPT gap analysis — feather-engine vs the target (Ladybird 96.77%)

Generated 2026-12-06 from the full-corpus aggregate (commit `62ae22c7a4b`).
Fork subtest pass rate: **92.01%**. Gap to Ladybird: **~4.76 points ≈ 88,800 subtests**.
Total failing subtests: 149,052 across 127,443 files.

Failure clusters ranked by failing-subtest count, grouped into three attack categories.

## Category A — feature absent or skeletal (biggest, most mechanical wins)

These areas score near zero because the feature is missing or barely started.
Each is a large contiguous block of subtests that moves the number fast once the
feature lands.

| Area | Pass rate | Failing subtests | Share of all failures |
|---|---:|---:|---:|
| /webnn | 1.1% | 1,950 | 1.3% |
| /webcodecs | 0.3% | 1,468 | 1.0% |
| /webrtc | 0.5% | 1,466 | 1.0% |
| /service-workers | 4.9% | 725 | 0.5% |
| css/css-typed-om | 4.2% | 1,112 | 0.7% |
| css/motion | 2.3% | 3,732 | 2.5% |
| css/css-gaps | 9.2% | 3,166 | 2.1% |
| css/css-anchor-position | 14.3% | 11,378 | 7.6% |
| css/css-shapes | 8.9% | 6,153 | 4.1% |
| /scroll-animations | 14.3% | 1,747 | 1.2% |
| /mathml | 21.0% | 3,238 | 2.2% |
| /domparsing | 21.3% | 2,957 | 2.0% |
| /webdriver | 27.9% | 7,452 | 5.0% |
| /resource-timing | 26.9% | 725 | 0.5% |

**Category A total: roughly 47,000 failing subtests (~31% of all failures).**
Note: webdriver failing subtests may partly reflect the harness, not the product —
needs one triage pass before committing a lane.

## Category B — partial implementations with deep tails (grinding work)

| Area | Pass rate | Failing subtests |
|---|---:|---:|
| /editing | 74.4% | 15,313 |
| /html | 90.7% | 12,657 |
| /svg | 39.1% | 8,640 |
| css/css-grid | 68.6% | 4,808 |
| css/css-masking | 37.6% | 4,109 |
| css/css-values | 67.8% | 3,001 |
| css/selectors | 58.1% | 1,963 |
| css/css-fonts | 76.5% | 1,929 |
| /input-events | 37.9% | 1,899 |
| /mimesniff | 50.0% | 1,922 |
| /fetch | 83.3% | 1,590 |
| css/css-borders | 72.7% | 1,340 |
| css/css-transitions | 62.9% | 1,274 |
| /sanitizer-api | 50.5% | 1,241 |
| /url | 90.5% | 1,215 |
| css/css-color | 87.0% | 1,175 |
| css/css-text | 77.8% | 1,078 |
| css/css-flexbox | 78.4% | 1,067 |
| css/css-sizing | 84.1% | 1,062 |
| /pointerevents | 52.0% | 969 |
| css/css-multicol | 46.2% | 875 |
| css/cssom-view | 68.1% | 868 |
| /IndexedDB | 81.8% | 796 |
| /referrer-policy | 91.5% | 753 |
| /web-animations | 78.9% | 719 (in progress — linux lane series) |
| /content-security-policy | 80.6% | 668 |

**/editing, /html, /svg are the three biggest single non-CSS blocks (36,610 combined).**
/editing is mostly the contenteditable/execCommand surface; /svg at 39% suggests
large unimplemented chunks (likely SVG2 geometry/animation/scripting).

## Category C — stability noise (the crash/timeout tax)

593 CRASH files + 5,629 TIMEOUT + 2,249 ERROR files. Many timeouts cluster in
feature-absent areas (webnn 372, webcodecs 236, service-workers 195) and resolve
with the feature. But /html alone has 661 timeouts and 130 crashes — the heap
corruption dig directly taxes the score. Estimated recoverable: 2,000-6,000 subtests.

## Suggested attack order (most subtests per unit effort)

1. **css-anchor-position** (11,378) — single feature, huge block, spec is stable.
2. **/editing** (15,313) — contenteditable surface, self-contained.
3. **css-shapes + css/motion + css-gaps** (13,051) — adjacent CSS feature families.
4. **/svg** (8,640) — needs a triage pass to identify the absent chunks first.
5. **css-grid tail** (4,808) — partial, grinding.
6. **mathml** (3,238) — self-contained, upstream has partial work.
7. **Crash/timeout tax** — heap dig continues in parallel regardless.

Category A platform features (webnn/webcodecs/webrtc/service-workers) are individually
large but each is a multi-week implementation — sequence them after the cheap blocks
unless the user prioritizes otherwise. A realistic path past Ladybird (96.77%) needs
~89k subtests: items 1-6 plus the stability tax yield roughly 55-60k, so at least one
Category A feature (or the webdriver harness triage, 7.4k) is required to cross.

---
Methodology: per-test-file results from aggregate-summary-v2.json (wpt.fyi shape),
failing subtests = total - passed per file, grouped by directory. Pass rates are
subtest-weighted within each directory.
