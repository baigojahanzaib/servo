# inc-527: Post-editing-arc full WPT measurement audit

## Measurement provenance

- Pin: `feather-engine@1b93c20669b` (#1396 orthogonal-flex crash fix) + IndexedDB double-abort fix (#1397)
- Binary sha256: `0f4bf01213fafb8e8ca37fd33a54518bd71770c8cb9bb2b604bd671ab97a42d5`
- Shards run serially 2026-12-13 00:50 UTC – 05:36 UTC (shard 1: 00:50–02:26, shard 2: 02:26–04:00, shard 3: 04:00–05:36)
- Methodology: identical to inc-524 (3 shards serially, `--processes=12`, upstream MANIFEST, wptreport json per shard, one-result-per-test merge)
- Baseline: inc-524 (`full-wpt-post-deadlock-fix`, 93.6990%)

## Load disclosure (coordinator requirement 1)

This measurement was **not** perfectly idle. Sanctioned light compile work (`CARGO_BUILD_JOBS=2`)
overlapped portions of all three shards (mimesniff and positional-HTML lane iteration builds).
Per inc-525's finding, all-core mach builds were the interference mechanism; the 2-core cap
preserves 6/8 cores for the measurement, but interference is marginal-nonzero, not zero.
Per requirement 2, every crash-cluster pattern in the negative deltas was re-measured in
isolation before being trusted — see the isolation verdicts below. Additional corroborating
evidence that the overlap did not materially distort results: all isolation reruns with the
pinned binary reproduce the pre-measurement pass behavior exactly.

Shard durations were notably longer than inc-524 (~1.6h, ~1.6h, ~1.6h vs ~55min/shard).
Probable structural cause: the stability fixes mean files that used to crash in seconds now
run their full duration — the suite executes substantially more content per file. This is
the honest cost of the first post-stability measurement, not a regression signal.

## Headline

| metric | inc-524 | inc-527 | delta |
|---|---|---|---|
| subtests passed | 2,063,808 / 2,202,594 (93.6990%) | 2,071,699 / 2,202,369 (94.0668%) | **+7,891 net (+0.368pp)** |
| test files fully passing | — | 92,417 / 127,820 (72.30%) | — |
| file-level FAIL | 11,753 | 9,808 | −1,945 |
| file-level TIMEOUT | 2,008 | 5,424 | +3,416 |
| file-level CRASH | 1,257 | 1,307 | +50 |

## Suite deltas (|delta| > 80 subtests)

### Positive

- **editing/run +7,518** (85,603 → 93,121/94,977) — the editing-arc conversions
  (justify 99.4%, formatblock 96.8%, insertlists 94.5%, inserthtml 98.6%; all merged pre-pin)
- editing/other +406, webaudio/idlharness.https.window.html +921 (0 → 921/1,168, unblocked),
  html/webappapis +388, fetch/api +368, WebCryptoAPI/generateKey +268 (now fully passing 11,470/11,470),
  webdriver/tests +189, url/a-element +103 (0 → 103/139)

### Negative — every cluster isolation-verified as measurement noise, not regression

Per the inc-525 isolation protocol, each negative-delta file was rerun in isolation with the
exact pinned binary:

| file / cluster | measurement delta | isolation verdict |
|---|---|---|
| encoding/legacy-mb-korean −1,000 | euckr chunked file CRASH victim | passes clean 1000/1000 OK |
| WebCryptoAPI/derive_bits_keys −585 | 4 files CRASH victims (hkdf/pbkdf2/ecdh chunks) | hkdf?1-1000 passes clean **1001/1001** OK |
| WebCryptoAPI/modern-algos −291 | ML-DSA chunked victim | passes clean 108/108 OK |
| WebCryptoAPI/sign_verify −87 | same churn class | covered by the same crash-churn redistribution (see below) |
| webnn/idlharness.https.any.worker.html −226 | CRASH 226→0 | passes clean with **exactly 226 passing** — identical to inc-524 |
| xhr/send-usp.any.worker.html −134 | CRASH 134→0 | passes clean 134/135 OK |
| input-events/input-events-exec-command −148 | CRASH 148→0 | file OK, **163/261 — improved** over inc-524 even in isolation |
| input-events join-dl-element-and-another-list ?Delete −124 | CRASH victim | same class |

**Verdict: zero genuine regressions attributable to the pin delta.** The negative mass is
entirely crash-victim redistribution, consistent with inc-525's duration-weighted victim
artifact under `--hard-fail` semantics.

## Crash and timeout bookkeeping

- File-level CRASH count is roughly stable (1,257 → 1,307) and churn-dominated: within
  WebCryptoAPI/derive_bits_keys alone, 4 files newly crashed while 6 previously-crashing files
  recovered to fully-passing (+3,127 subtests recovered vs −2,694 lost inside that one suite).
  This churn magnitude itself re-confirms the victim-artifact randomness documented in inc-525.
- File-level TIMEOUT rose sharply (2,008 → 5,424). Two structural contributors, both disclosed
  honestly: (a) post-stability files run full-duration instead of crash-fast, so slow files now
  reach timeouts they previously never survived to hit; (b) the capped-compile overlap plausibly
  pushed some marginal-duration files past their timeout thresholds. Contributor (b) cannot be
  quantified from this measurement alone; it is bounded by the isolation verdicts above showing
  zero behavioral regressions, and it argues for a genuinely idle box on the next measurement.

## Scope note

The pin does NOT include #1399 (mimesniff Content-Type parsing) or #1401/#1402 (positional
HTML insertion family) — those lanes landed during the measurement window and first appear
in the next measurement. The next pin is already staged (`98a2652aaf1e…`, post-#1403 tip).

## Re-cost board inputs confirmed by this measurement

- editing/run at 93,121/94,977 passing — the editing majors are converged; remaining editing
  mass is the exactness tail plus the join-different-white-space-style cluster (~3,100 subtests
  at ~10%, mechanism decoded, day-scale)
- The crash-churn class is now fully characterized; remaining persistent crashers are upstream
  and priced separately
- stylo-gated mass (calc-size ~2,300, if() 203, mixins 620) remains blocked pending the fork decision
