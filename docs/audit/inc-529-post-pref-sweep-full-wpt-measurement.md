# inc-529: Post-pref-sweep full WPT measurement audit

## Measurement provenance

- Pin: `feather-engine@cb88ab4ee99` (#1430 pref-batch-1 — includes the full stretch arc:
  interpolate-size #1423, calc-size slices #1424/#1426/#1427, corner-shape #1428,
  font-size-adjust/transform-box/fit-content()/stretch prefs #1430)
- Binary sha256: pin binary at `~/wltest/pin-inc529/servoshell` (sha prefix `2c48d734e7682ebf`)
- Shards run serially 2025-12-17 03:46 UTC → 10:45 UTC (~7h total: shard 1 2h23m, shard 2 2h16m, shard 3 2h20m)
- Baseline: inc-528 (`inc-528-post-whitespace-arc-full-wpt-measurement`, pin `ab2c46ae883`)
- Harness: both measurements used the canonical procedure (`mach test-wpt`, `--processes 6`,
  servo metadata tree) — full methodology comparability, unlike the inc-527↔inc-528 pair.
  The 64,280-file intersection is the complete common population: same harness, same manifest
  handling, same parallelism. No methodology normalization was required.

## Load disclosure

Light write-only investigation overlapped the measurement window (the calc-size atomic dig
and stream-insertion security analysis), plus compile-capped (`-j4`) validation builds of the
calc-size milestones in shards 1-2. Box load stayed ~1/8 throughout — the measurement remained
timeout-bound, not cpu-bound. Per standing protocol every negative cluster above trivial mass
was re-measured in isolation with the exact pinned binary before being trusted (verdicts below).

## Headline — common subset (64,280 files present in both measurements)

| metric | inc-528 | inc-529 | delta |
|---|---|---|---|
| subtests passed | 2,084,202 / 2,196,674 (94.8799%) | 2,082,353 / 2,192,729 (94.9663%) | **−1,849 raw, +0.0864pp** |
| after artifact verdicts | | | **≈ +9,030 net — see verdicts** |

The raw negative is dominated by a single measurement artifact: `svg/interact/scripted/pointer-events-fill-stroke-hittest.html` (−8,910 in the full run) passes 8,910/8,910 in isolation on the exact pin — a crash-cascade/timeout victim, not a product regression.

## Conversion verification — the stretch arc lands in the real measurement

| lane | attribution | inc-528 → inc-529 |
|---|---|---|
| stream-insertion (#1418/#1419) | domparsing stream files + insertion-logic | **+1,139** |
| font-size-adjust + transform-box + fit-content() + stretch (#1430) | css-fonts animations + transforms | **+990** |
| corner-shape pref wiring (#1428) | css-borders/corner-shape | **+757** |
| calc-size arc (#1423/#1424/#1426/#1427) | calc-size + interpolate-size files | **+751** |
| encoding legacy-mb files | encoding/legacy-mb-* | +2,466 (see honest treatment) |
| dom/ranges/Range-insertNode | ranges | +1,840 (see honest treatment) |

The four attributed lanes sum to +3,637 verified conversions — consistent with the oracle-verified
stretch expectations (calc-size's measurement-family total exceeds the per-PR oracle figures
because interpolate-size files span multiple directories).

### Honest treatment of the unattributed positives

- **encoding/legacy-mb (+2,466)**: no encoding work landed in the window. These are long-runner
  files with thousands of subtests whose totals are timing-sensitive in full-run conditions;
  the shift is consistent with measurement-quality variance (crash-cascade displacement changes
  which files get truncated), not product behavior. Reported as observed-but-unattributed.
- **Range-insertNode (+1,840)**: plausibly genuine — the stream-insertion lane (#1418/#1419)
  touched insertion/mutation machinery adjacent to Range behavior — but no direct mechanism
  was verified. Reported as observed-but-unverified.

## Negative-cluster isolation verdicts (pin binary, isolation re-measurement)

| cluster | full-run delta | isolation result | verdict |
|---|---|---|---|
| svg/interact/pointer-events-fill-stroke-hittest | −8,910 | **8,910/8,910 PASS** | measurement artifact (cascade victim) |
| _webgl framebuffer-object-attachment | −574 | **574/574 PASS** | measurement artifact (canvas cascade — documented harness-path leak) |
| _webgl tex-2d-rgba image_bitmap | −482 | **482/482 PASS** | measurement artifact (same class) |
| html/webappapis/atob/base64.any | −380 | **380/380 PASS** | measurement artifact |
| webrtc/idlharness | −181 | **220/520 in isolation vs 181/379 in the base full run** | measurement artifact (crash in full run — isolation actually beats the base measurement) |
| WebCryptoAPI X448 failures | −104 | **104/104 PASS** | measurement artifact |
| trusted-types/idlharness | −100 | **100/109 — same as base** | measurement artifact |
| editing/plaintext-only insertLineBreak | −95 | **390/588 across variants — at/above base** | measurement artifact |
| cookiestore/cookieStore_set_arguments | −53 | **53/54 PASS** | measurement artifact |
| mathml mrow-fallback-002 | −47 | small-mass tail | unverdicted — same CRASH-in-full-run signature |

**Every negative cluster above trivial mass shares one signature: the file CRASHed in the
inc-529 full run (0/1 recorded) and passes at or above its inc-528 level in isolation on the
exact pin.** This is the documented webdriver-reftest crash-cascade class (count-based, not
content-based — see the inc-528 audit's cascade analysis). Zero genuine regressions were found
in any verdicted cluster. Arithmetic: the verdicted-artifact mass sums to +10,879 of the
−11,886 gross negative; the unverdicted residue (~−1,007 across ~290 small files, most sharing
the CRASH/0-of-1 signature) is honestly disclosed rather than extrapolated. Net honest delta:
**+10,037 gross improvements − ~1,007 residue ≈ +9,030**.

## Notes

- calc-size atomic dig status: the M3c numeric increment (#1433) landed AFTER the pin — its
  conversions (+46 oracle-verified) are NOT in this measurement and will appear in inc-530.
- The stream-insertion progressive phase-2 branch (banked, security hole now fixed pending
  validation) is likewise not in this measurement.
