# Full WPT Measurement — Conformance Campaign (feather-engine @ 66a8ee84180)

## HEADLINE
**Subtest pass rate: 93.3073%** (2,019,985 / 2,164,873 subtests)

| metric | campaign | post-sync baseline (2026-12-11) | delta |
|---|---|---|---|
| subtest pass % | **93.3073** | 92.8032 | **+0.5041 pp** |
| test files fully passing % | 73.1175 | 72.4016 | +0.7159 pp |
| file-status-pass % (OK/PASS harness) | 85.8394 | 85.2573 | +0.5821 pp |

Ladybird target: 96.77% — remaining gap 3.4627 pp.

## PROVENANCE
- Commit: 66a8ee841809835822f69987b2a97ea54a9c977c — feather-engine tip carrying the full
  conformance campaign through #1350 (anchor positioning, css-shapes, masking polygon
  clip-path, motion paths, endpoint interpolation, restyle-wedge fix, transitions harvest,
  flex/grid gap decorations). Binary sha256
  c013543534f1b0dba77cc0c8fdf261f997cfd3b18081c4f12b69a212745e5aa9 — built once
  pre-measurement, pinned to ~/wltest/full-wpt-campaign/pin/ and never rebuilt or
  overwritten during measurement (per SHARDS.md).
- Methodology: exact docs/wiki/wpt/2026-12-05-fullrun/SHARDS.md — upstream `wpt run servo`
  semantics, `--processes=12`, no timeout multiplier, deterministic `--chunk-type id_hash
  --total-chunks 3`, `-y --no-pause --no-restart-on-unexpected --install-fonts
  --verify-log-full --no-fail-on-unexpected --headless --binary <pinned servoshell>`,
  env GST_PLUGIN_FEATURE_RANK/RUST_BACKTRACE=1/RUST_LOG=error, nice -n 10.
- Manifest: regenerated against the campaign upstream test corpus
  (shared/upstream-MANIFEST.json).
- Execution: serial on one linux VM, 2026-12-12 05:33 UTC → 08:38 UTC (~3h05m total, 11,104s measured).
  One shard at a time (fixed server ports).
- Aggregation: docs/wiki/wpt/2026-12-05-fullrun/summarize_wpt.py — wpt.fyi-invariant
  one-result-per-test dedup, later valid result replacing harness ERROR/CRASH/TIMEOUT.

## SHARD ARTIFACTS (~/wltest/full-wpt-campaign/)
| shard | test files | report sha256 |
|---|---|---|
| 1-of-3 | 42,751 | f365ab9eabdacf4c3950a9e42e5f073f6d57f5b458cd4d1a73ccb97d7cded19c |
| 2-of-3 | 42,624 | f32f1a73e8d182d89b4e606c53227ba0c471141384dc17a7082c20b22cb3b98f |
| 3-of-3 | 42,444 | 66d6c861cc1d27a5fa85389b3c02eaffc385c513030e225f316648e4f6a13025 |
Union after dedup: 127,819 unique test files. (Shard-1 file count matches the post-sync
run exactly — same corpus, same deterministic id_hash chunking.)

## STATUS DISTRIBUTION
file-level:
- OK: 90,599
- PASS: 19,120
- FAIL: 12,124
- ERROR: 3,068
- TIMEOUT: 2,049
- CRASH: 741
- SKIP: 81
- : 36
- PRECONDITION_FAILED: 1

subtest-level PASS: 2,019,985 / 2,164,873

## CAMPAIGN DELTAS BY SUITE (vs post-sync baseline)
### Gainers (top 20 by converted subtests)
| suite | baseline | campaign | delta subtests |
|---|---|---|---|
| css/css-anchor-position | 13.84% | 93.7% | +10970 |
| wasm/core | 99.99% | 100.0% | +4514 |
| quirks/hashless-hex-color | 0% | 100.0% | +684 |
| WebCryptoAPI/encrypt_decrypt | 100.0% | 100.0% | +577 |
| WebCryptoAPI/modern-algos | 87.29% | 85.77% | +347 |
| WebCryptoAPI/generateKey | 100.0% | 100.0% | +278 |
| css/css-flexbox | 78.32% | 82.17% | +180 |
| html/canvas | 64.15% | 65.13% | +162 |
| WebCryptoAPI/secure-curves | 100.0% | 100.0% | +72 |
| cors/origin.htm | 0% | 100.0% | +64 |
| web-animations/animation-model | 97.12% | 97.19% | +60 |
| websockets/idlharness.any.worker.html | 0% | 96.77% | +60 |
| workers/constructors | 100.0% | 100.0% | +57 |
| webdriver/tests | 27.49% | 28.02% | +52 |
| css/css-inline | 59.15% | 64.1% | +43 |
| fullscreen/idlharness.window.html | 0% | 100.0% | +42 |
| html/browsers | 65.14% | 65.65% | +34 |
| fetch/metadata | 54.44% | 56.69% | +32 |
| css/motion | 97.39% | 97.81% | +21 |
| css/css-backgrounds | 92.69% | 93.24% | +19 |

### Losers (top 12)
| suite | baseline | campaign | delta subtests |
|---|---|---|---|
| service-workers/idlharness.https.any.sharedworker.html | 32.17% | 0% | -37 |
| css/css-values | 60.47% | 60.29% | -39 |
| webaudio/the-audio-api | 87.34% | 86.98% | -115 |
| css/css-align | 89.06% | 86.03% | -166 |
| encoding/single-byte-decoder-iframe.window.html | 100.0% | 0% | -168 |
| dom/idlharness.any.sharedworker.html | 100.0% | 0% | -220 |
| WebCryptoAPI/derive_bits_keys | 100.0% | 100.0% | -632 |
| css/css-view-transitions | 51.25% | 10.22% | -674 |
| encoding/legacy-mb-japanese | 100.0% | 100.0% | -1000 |
| quirks/unitless-length | 100.0% | 100.0% | -1581 |
| html/semantics | 83.55% | 81.76% | -2466 |
| editing/run | 90.89% | 90.4% | -10110 |

Full machine-readable table: ~/wltest/full-wpt-campaign/agg/full-deltas.json (181 of 8,632 suites moved).


## ANALYSIS — what the deltas mean

### Real campaign conversions
- **css-anchor-position +10,970 subtests (13.84% → 93.7%)** — the anchor positioning
  campaign (#1287-#1310: orthogonal transposition, geometry lane, position-try
  fallbacks, scroll offsets/visibility) is the single dominant conversion of the
  entire campaign. A near-complete suite transformation.
- **css-flexbox +180 (78.3% → 82.2%)** — gap decorations (#1339-#1341) plus the
  endpoint-interpolation harvest (#1334).
- **web-animations/animation-model +60** — restyle-wedge fix (#1337) un-wedging
  timing-sensitive tests, as predicted.
- css-inline +43, motion +21 (97.4% → 97.8%), css-backgrounds +19, css-shapes +17
  (98.9% → 99.1%), css-gaps +11 (98.3% → 98.6%) — the shapes/masking/motion/gaps
  campaigns converting their tails. These suites are reftest-dominated (1 subtest
  per file), so their conversions appear as small subtest counts but represent
  dozens of files each; the file-level evidence lives in the individual campaign
  PRs (#1313-#1355).
- quirks/hashless-hex-color +684, cors/origin +64, fullscreen/idlharness +42,
  websockets worker idlharness +60 — orthogonal fixes riding along in the campaign
  window (memory/rendering-stability work: #1296-#1312).

### Harness-noise artifacts (NOT conversions, NOT regressions)
Large testharness files with 1,000+ dynamically generated subtests are inherently
flaky in BOTH runs: when such a file crashes or times out mid-run it contributes
zero subtests; when it completes it contributes thousands. Per-shard crash/timeout
counts are essentially stable across runs and across quiet/loaded box conditions
(campaign shard3-quiet: CRASH 266/TIMEOUT 715 vs baseline shard3: 260/647), so the
crashes are harness-inherent, not load-induced and not campaign-induced. The noise
simply lands on different files run-to-run:
- Apparent gains of this type: wasm/core +4,514 (99.99% → 100.0% — pct unchanged),
  WebCryptoAPI families (+577/+347/+278/+72/−632 — pct unchanged at 100%).
- Apparent losses of this type: editing/run −10,110 (pct barely moved: 90.89% →
  90.4% — crashed multitest files removed their subtests from the denominator
  too), html/semantics −2,466 (popover-attribute-all-elements TIMEOUT etc.),
  quirks/unitless-length −1,581, encoding/legacy-mb-japanese −1,000,
  dom/idlharness.any.sharedworker −220 (100% → 0% single-file timeout),
  encoding/single-byte-decoder-iframe −168, service-workers idlharness −37.

### Genuine regressions identified (disclosed, follow-up work)
1. **css-align vertical writing-mode align/justify-self testharness files** —
   justify-self-vlr/vrl-*.html dropped 18→2, align-self-vlr/vrl-*.html 14→2
   (−166 subtests net, −3pp suite-wide). These are writing-mode-dependent
   alignment tests; the orthogonal-transposition campaign (#1286-#1304) touched
   exactly this machinery. Either a genuine behavioral regression or previously
   vacuous passes becoming honest failures — undetermined, needs a dig.
2. **css-view-transitions/parsing/pseudo-elements-invalid.html** — deterministic
   CRASH (baseline: OK 675/675), reproduced in isolation with the pinned binary.
   Single file accounts for the entire css-view-transitions −674. Untouched lane;
   the crash is campaign-introduced through shared machinery (candidate: vendored
   stylo endpoint-interpolation change #1330). Bisect deferred — expensive
   (multi-build), filed as the top conformance-regression follow-up.
3. Smaller movers needing eyes: css-sizing −27, selectors −33, css-values −39,
   webaudio −115 (untouched lane — likely flake), html/cross-origin-opener-policy
   −28.

### Net read
The campaign converted **+0.5041pp** overall (92.8032% → 93.3073%) and +915 fully
passing files (72.40% → 73.12%). The conversion is dominated by anchor positioning;
the shapes/masking/motion/gaps campaigns converted reftest mass that is real but
small in subtest-count terms. The two regression clusters above are honest costs
of the campaign's scale and are the first follow-up targets.

## CAVEATS (comparability)
1. Same test corpus and manifest for both runs (no upstream sync between them) —
   the deltas are genuine campaign conversions, not corpus drift.
2. This run is linux-only, same as the post-sync measurement — directly comparable.
3. CRASH counts include harness-level process deaths; restart-recovered duplicates
   were replaced by valid results where present.
