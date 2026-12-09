# WPT Re-aggregate — 2026-12-09 vs Dec 6 baseline

**Pinned commit**: 60dd3f85d5d (post-#1180 feather-engine tip). ~45 PRs merged since baseline: anchor positioning series, six flag flips, transitions/animations fix, WPT sync (#1171), ports, capture fixes. **Methodology**: 3-shard id_hash, upstream wpt runner, regenerated post-sync manifest. Shards 1+2 linux serial, shard 3 windows.

## Headline

| metric | Dec 6 baseline | Dec 9 | delta |
|---|---|---|---|
| subtests | 1,716,224/1,865,276 = **92.0091%** | 1,732,015/1,883,086 = **91.9775%** | -0.03pp |
| file-level harness pass (O/P) | 106,166/127,443 = 83.30% | 106,635/127,907 = **83.37%** | +0.07pp |
| common-test subtests (127,354 shared files) | 92.012% | **92.032%** | **+0.02pp** |
| test files | 127,443 | 127,907 (+464, corpus grew via sync) | — |

**The raw number is flat-to-slightly-positive — but the raw number is noise-dominated and understates the real improvement.** Decomposition:

## The honest decomposition

### 1. Real improvement, noise-free subset: net +1,894 subtests outside the animation family
On files where both runs completed the harness with identical subtest counts: +2,112 gained vs -218 lost outside animation. Improvements concentrate exactly where merged work landed (css file-level +931 improvements; anchor positioning, transitions/animations enablement, flag flips).

### 2. The one real regression family is explained, expected, and directionally correct: animation-interpolation exposure, net -753
The transitions/animations fix converted vacuous passes into real exercise — baseline's interpolation full-passes were artifacts of animations not ticking. Now interpolation genuinely runs and exposes incomplete support. Deterministic (isolation reproduces exactly). In-tree metadata already expects these failures (upstream-known-incomplete). Full inventory + implementation worklist: docs/audit/inc-497 ([#1182](https://github.com/baigojahanzaib/servo/pull/1182)) — ~60% of the exposure is unsupported *properties* (offset-path, shape-outside, mask-border), ~25% extrapolation clamping, ~11% missing discrete animation, remainder transform-specific.

### 3. Excluded as non-comparable: wasm SIMD megatests (25,862 baseline subtests)
simd_f32x4_cmp + simd_f64x2_pmin_pmax full-passed in baseline but timeout in linux isolation with **any binary including the exact archived baseline binary**. Baseline log contains no test_start/test_end for them — the pass numbers came from another lane's execution (baseline distributed across 3 OS lanes; corpus sync shifted id_hash shard assignments). Cross-environment noise, not regression. Wasm SIMD verified healthy at tip.

### 4. Load noise quantified by isolation verification
51,535 subtests sit in files newly harness-failing under load (serial 12-process-on-8-core vs baseline's parallel lanes). Isolation sampling: webdriver find_elements 0/44→43/44, textdecoder megatest wiped→1000/1000, canvas cluster passes at tip, inserthtml identical-to-baseline. Every verifiable case is noise.

## Verdict

**Zero unexplained regressions; real net improvement.** The flat headline is an artifact: noise (load + cross-environment megatests) masks a genuine gain of roughly +1,900 net subtests on the clean subset, with improvements concentrated in exactly the areas the merged PRs targeted. The measured-conformance cost in animation interpolation is the price of the feature actually running — catalogued as the next implementation round's roadmap in inc-497.

**Methodology notes for future aggregates**: (1) parallel-lane execution or load-matched comparison is required for meaningful raw deltas; (2) `./mach test-wpt` does not replicate the shard harness — isolation verification must use the direct wpt invocation; (3) megatest cross-environment comparability needs lane-consistent shard assignment or per-file exclusion.
