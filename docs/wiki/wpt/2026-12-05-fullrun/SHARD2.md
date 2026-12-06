# Full WPT shard 2 result — Mac lane

Shard 2 of the coordinated three-lane full-corpus measurement completed on
2026-12-06. See `SHARDS.md` for the shard definitions, commands, and aggregate
methodology.

## Result

| Metric | Value |
| --- | ---: |
| Test files reported | 42,519 |
| Subtests passed | 628,125 / 678,444 |
| Subtest pass rate | 92.5832% |
| Fully passing test files | 30,429 / 42,519 |
| Strict file pass rate | 71.5657% |
| Harness-status passing files (`OK`/`PASS`) | 35,252 / 42,519 |
| Wall-clock duration | 6,773.525s (1h 52m 54s) |

File-status counts: `OK` 29,195; `PASS` 6,057; `FAIL` 4,504; `TIMEOUT` 1,787;
`ERROR` 811; `CRASH` 138; `SKIP` 27.

Subtest-status counts: `PASS` 628,125; `FAIL` 45,990; `ERROR` 2,980;
`NOTRUN` 819; `TIMEOUT` 478; `PRECONDITION_FAILED` 52.

## Coverage validation

The exact shard invocation's `--list-tests` output contains 42,670 tests. The
report contains 42,519 unique rows, with no duplicates and no extra tests. All
151 unreported tests are unsupported print tests, including print media and
`print.tentative` variants, so coverage is complete for the runnable corpus in
this product configuration.

The Mac lane reported runner exit code 0.

## Measurement identity

- Engine binary version: `Servo 0.9.0-62ae22c7a`
- Engine commit: `62ae22c7a4b24482454532a74172f1739f00382f`
- Platform: macOS 26.6.2 arm64 (Apple silicon)
- Chunking: `--chunk-type id_hash --total-chunks 3 --this-chunk 2`
- Runner semantics: upstream `wpt run servo`, `--processes=12`, no timeout multiplier
- Run start/end timestamps in report: `1796516249720` to `1796523023245`

## Artifacts

- Compressed raw wptreport: <https://app.devin.ai/attachments/1292153e-02b5-41d0-8602-81d0d789a0a3/wptfyi-wptreport.json.zst>
- Aggregate summary JSON: <https://app.devin.ai/attachments/76c5cf46-14b2-4970-92e7-e80595739600/summary.json>
- Compact wpt.fyi-shaped summary-v2 JSON: <https://app.devin.ai/attachments/ab4a05c8-527f-4195-b6ed-2c22da096b32/summary-v2.json>
- SHA-256 manifest: <https://app.devin.ai/attachments/18679cce-3c39-448b-b9c6-bfabaca8807b/SHA256SUMS>
- Original uncompressed upload from the Mac lane: <https://app.devin.ai/attachments/5f2d91f9-6463-4e05-bcee-9c282cf49e75/wptfyi-wptreport.json>

SHA-256 of the uncompressed raw report:
`3b56639879f7d08ac24fa07cd80663cefd800a642d1a224e069dc50750109963`.
SHA-256 of the compressed raw report:
`cf11e4c6dc09237c61c6118b215c7eccf1d953f1ccef557609b2c398e6837b14`.
