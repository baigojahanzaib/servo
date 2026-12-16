# inc-528: Post-whitespace-arc full WPT measurement audit

## Measurement provenance

- Pin: `feather-engine@ab2c46ae883` (#1411 pre/block white-space join consensus — includes the full jdws arc #1408/#1409/#1410, positional-HTML insertion #1401/#1402/#1403, mimesniff Content-Type parsing #1399)
- Binary sha256: `d90cacfa74206dbc358a40fdb7a9308e56e852cc7857bb903653d888d81021bc`
- Shards run serially 2026-12-13 08:29 UTC → 2026-12-16 21:16 UTC (wall time includes a ~3.5-day VM suspension mid-shard-3; pure run time ~6h45m across the three shards: 2h17m + 2h14m + ~2h15m)
- Baseline: inc-527 (`full-wpt-post-stability`, published headline 94.0668%)

## Methodology divergences from inc-527 — read before any comparison

Two harness-level divergences were discovered during aggregation. Both are disclosed honestly;
the headline comparison below is therefore computed on the **60,085-file intersection** of the
two measurements, which is the only valid apples-to-apples population.

1. **Entry point and manifest.** inc-527 invoked raw wptrunner (`tests/wpt/tests/wpt run`) with
   the upstream WPT manifest and no servo metadata. inc-528 invoked `./mach test-wpt`, which
   applies servo's `include.ini` and metadata tree. Consequences:
   - inc-527's population included `third_party/test262` (~54k files) and excluded `_mozilla`/`_webgl`; inc-528's is the reverse. The suite-wide totals are **not** comparable — only the intersection is.
   - inc-527 applied no ini expectations; inc-528 honors servo's metadata, including upstream-synced `disabled:` entries. This fully explains the apparent "SKIP anomaly" observed mid-measurement: `css-transitions/properties-value-001`, `properties-value-inherit-001/002` and `encoding/unsupported-labels` carry `disabled:` markers in the current tree (e.g. bugzilla 1472172), so mach skips them while the metadata-less inc-527 run executed them. ~995 subtests of negative delta are pure methodology artifact, not product behavior.
2. **Parallelism.** inc-527 ran `--processes 12`; inc-528 ran `--processes 6` (more conservative for the 8-core box). Lower parallelism reduces crash-cascade victim artifacts — visible in the CRASH count dropping 618 → 488 on the common subset despite the pin adding no crash fixes in that area.
3. **Test content drift.** Test files come from the working tree at measurement time; the 07-12 upstream WPT sync (#1171) landed between the two measurements, so some common-path files have different content/subtest counts for reasons unrelated to the binary (most visibly the WebCryptoAPI `modern-algos` reorganization).

## Load disclosure

Sanctioned compile-capped (`CARGO_BUILD_JOBS=2`) build work overlapped the first ~40 minutes of
shard 1 (the webdriver session-robustness lane, #1414). After that the box ran the measurement
exclusively — the closest-to-idle measurement of the campaign. Per standing protocol, every
negative-delta crash cluster was re-measured in isolation with the exact pinned binary before
being trusted (verdicts below).

## Headline — common subset (60,085 files present in both measurements)

| metric | inc-527 | inc-528 | delta |
|---|---|---|---|
| subtests passed | 1,986,809 / 2,076,238 (95.6927%) | 1,999,042 / 2,077,078 (96.2430%) | **+12,233 net, +0.550pp** |
| file-level CRASH | 618 | 488 | −130 |
| file-level ERROR | 1,179 | 741 | −438 |
| file-level TIMEOUT | 4,240 | 4,195 | −45 |
| file-level FAIL | 7,142 | 7,132 | −10 |

inc-528 suite-wide (different population — includes `_mozilla`/`_webgl`, excludes test262):
2,084,201 / 2,165,864 subtests = **96.2295%** across 64,280 files, 40,019 fully passing (62.26%).

## Conversion verification — the banked arc lands in the real measurement

| lane | file(s) | inc-527 → inc-528 |
|---|---|---|
| jdws arc (#1408/#1409/#1410) | join-different-white-space-style-paragraphs + left/right line/paragraph variants | ~10% → **100% on every variant** (33/33, 57/57, 76/76, 22/22 … across all three methods) |
| pre/block joins (#1411) | join-pre-and-other-block | ~6/50 → ~28/50 per variant (+192 total) |
| positional insertion (#1401/#1402) | positional-methods 8/480 → **480/480**; template-child 0/6 → 6/6; insertion-methods-html-element 2/26 → 26/26 | +~750 |
| mimesniff parsing (#1399) | mime-types/parsing.any (both variants) | 942/1904 → 1204/1904 each (+524 total) |

Suite-level net deltas (common subset): editing **+7,071**, WebCryptoAPI +2,668*, fetch +1,673,
streams +1,322*, IndexedDB +1,122*, domparsing +749, mimesniff +526.

\* the starred suites are partly or wholly measurement-noise reversals: inc-527 ran at 12
processes under heavier load, so more of its files crash-aborted with zero recorded subtests;
inc-528 re-runs them clean. WebCryptoAPI additionally gained restructured/renamed tests from
the upstream sync. Neither represents a product change shipped in this window.

## Negative deltas — every one verdicted

All negative clusters ≥100 subtests, isolation-verified with the pinned binary
(`--processes 2`, single-file or single-directory runs):

| cluster | in-measurement delta | isolation verdict |
|---|---|---|
| dom/ranges/Range-insertNode | −1,840 (CRASH) | 1,840/1,840 clean pass — **victim artifact** |
| encoding sjis-decode-ms_kanji ?1-1000 | −1,000 (CRASH) | clean pass — **victim artifact** |
| encoding euckr-decode-cseuckr ?7001-8000 | −1,000 (CRASH) | 17,048/17,048 clean pass — **victim artifact** |
| WebCryptoAPI wrapKey_unwrapKey | −472 (CRASH) | clean pass — **victim artifact** |
| encoding eucjp-encode-href-errors-misc | −431 (CRASH) | 431/431 clean pass — **victim artifact** |
| websockets constructor/004 (?default + ?wss) | −322 combined (CRASH) | 483/483 clean pass all variants — **victim artifact** |
| modern-algos ML-DSA generateKey worker | −108 (CRASH) | directory runs to completion, zero crashes — **victim artifact** (servo's ML-DSA failures are pre-existing spec-non-support, identical in both measurements) |
| css-transitions properties-value-001/inherit-001/002, encoding unsupported-labels | −995 combined (SKIP) | **methodology artifact** — upstream `disabled:` metadata honored by mach but invisible to inc-527's metadata-less run |

Suite-level negatives resolve the same way: dom −1,616 ≈ Range-insertNode victim artifact;
encoding −1,459 ≈ the three encoding victim artifacts; websockets −313 ≈ constructor/004;
css −983 ≈ the SKIP methodology artifacts. Residual noise is within the established
crash-cascade/timeout variance band.

**Zero genuine product regressions detected.**

## Re-cost board state (unchanged since the probe pass, confirmed by this measurement)

- Everything large and remaining is stylo-gated (calc-size ~2.3k etc. — fork decision), Chromium-only-proposal (parked: PI-attributes, stream-*, TT parser-options), multi-week architectural (WebCodecs), or exactness tail (dropped per discipline).
- The one genuine consensus lane in the priced tail: **stream-insertion family** (~1,695 subtests, multi-day architectural) — next lane per the coordinator's resume order.
- inc-527's 94.0668% suite-wide headline is not reproducible on the current tree because the suite definition itself changed (test262 out, `_mozilla`/`_webgl` in). Going forward, measurements should standardize on one entry point — recommend `./mach test-wpt` since it honors servo's own metadata — so audits compare like with like.

## Artifacts

- Shard reports: `~/wltest/inc528/shard-{1,2,3}-of-3/wptfyi-wptreport.json` (sha-pinned binary above)
- Isolation verdicts log: `~/wltest/inc528/isolation-verdicts.txt`
- Driver + progress log: `~/wltest/inc528/driver.sh`, `~/wltest/inc528/progress.log`
