# Full WPT Measurement — Post-Upstream-Sync (feather-engine @ 38c1a6de7ee)

## HEADLINE
**Subtest pass rate: 92.8032%** (2,019,009 / 2,175,582 subtests)

| metric | post-sync | pre-sync baseline (2026-12-05) | delta |
|---|---|---|---|
| subtest pass % | **92.8032** | 92.0091 | **+0.7941 pp** |
| test files fully passing % | 72.4016 | 72.0 | +0.40 pp |
| file-status-pass % (OK/PASS harness) | 85.2573 | 83.3047 | +1.9526 pp |

Ladybird target: 96.77% — remaining gap 3.97 pp.

## PROVENANCE
- Commit: 38c1a6de7ee — merge head of PR #1283 (upstream servo/servo main@6099a3518be,
  347 commits, merged into feather-engine). Binary built once pre-measurement,
  never rebuilt or overwritten during measurement (per SHARDS.md).
- Methodology: exact docs/wiki/wpt/2026-12-05-fullrun/SHARDS.md — upstream `wpt run servo`
  semantics, `--processes=12`, no timeout multiplier, deterministic `--chunk-type id_hash
  --total-chunks 3`, `-y --no-pause --no-restart-on-unexpected --install-fonts
  --verify-log-full --no-fail-on-unexpected --headless --binary target/release/servoshell`,
  env GST_PLUGIN_FEATURE_RANK/RUST_BACKTRACE=1/RUST_LOG=error, nice -n 10.
- Manifest: regenerated against post-sync upstream test corpus
  (shared/upstream-MANIFEST.json).
- Execution: serial on one linux VM, 2026-12-11 02:17 → 05:28 UTC (~3.1h total;
  shards 58/65/57 min). One shard at a time (fixed server ports).
- Aggregation: docs/wiki/wpt/2026-12-05-fullrun/summarize_wpt.py — wpt.fyi-invariant
  one-result-per-test dedup, later valid result replacing harness ERROR/CRASH/TIMEOUT.

## SHARD ARTIFACTS (~/wltest/full-wpt-sync/)
| shard | test files | report sha256 |
|---|---|---|
| 1-of-3 | 42,751 | a82874a9318a0030bb592e62519c40de3fd8fcfb53b9dea3cf02ba2eeb08affa |
| 2-of-3 | 42,624 | d0b27c69839048269a6fb6de866b4541f14bf8ff8b0fb0450713ca4d1be91b1c |
| 3-of-3 | 42,444 | 57caa148d05be7ee73783dfcaea1017161096e91defdbe71854f8b4b7b79888e |
Union after dedup: 127,819 unique test files.

## STATUS DISTRIBUTION
Files: OK 90,632 / PASS 18,343 / FAIL 13,120 / ERROR 3,065 / TIMEOUT 1,840 / CRASH 701 / SKIP 81 / other 38.
Subtests: PASS 2,019,009 / FAIL 144,292 / ERROR 7,025 / NOTRUN 3,557 / TIMEOUT 1,563 / PRECONDITION_FAILED 136.

## CAVEATS (comparability)
1. Test corpus grew: 2,175,582 subtests vs baseline's 1,865,276 — upstream added/changed
   tests in the sync window. The rates are methodology-comparable, not identical-corpus.
2. This run is linux-only; the original baseline aggregated linux+mac+windows lanes.
   Linux-only is more reproducible but not perfectly comparable to the cross-platform number.
3. CRASH count (701 files) includes harness-level process deaths; per the aggregation
   script, restart-recovered duplicates were replaced by valid results where present.
