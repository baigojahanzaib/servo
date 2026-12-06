# Full WPT shard 3 result — Windows lane

Shard 3 of the coordinated three-lane full-corpus measurement completed on
2026-12-06. See `SHARDS.md` for the shard definitions, commands, and aggregate
methodology.

## Result

| Metric | Value |
| --- | ---: |
| Test files reported | 42,378 |
| Subtests passed | 499,305 / 550,071 |
| Subtest pass rate | 90.771% |
| Fully passing test files | 30,680 / 42,378 |
| Strict file pass rate | 72.3961% |
| Harness-status passing files (`OK`/`PASS`) | 35,512 / 42,378 |
| Wall-clock duration | 14,887.820s (4h 8m 8s) |

File-status counts: `OK` 29,058; `PASS` 6,454; `FAIL` 3,901; `TIMEOUT` 1,948;
`ERROR` 737; `CRASH` 253; `SKIP` 27.

Subtest-status counts: `PASS` 499,305; `FAIL` 47,288; `ERROR` 1,610;
`NOTRUN` 1,218; `TIMEOUT` 615; `PRECONDITION_FAILED` 35.

## Coverage validation

The exact shard invocation's `--list-tests` output contains 42,520 tests. The
report contains 42,378 unique rows, with no duplicates and no extra tests. All
142 unreported tests are unsupported print tests, so coverage is complete for
the runnable corpus in this product configuration.

The Windows lane completed and produced final valid JSON. Its stderr artifact
contains only benign module/tty warnings.

## Measurement identity

- Engine binary version: `Servo 0.9.0-62ae22c7a4b`
- Engine commit: `62ae22c7a4b24482454532a74172f1739f00382f`
- Platform: Windows Server 10.0.20348 x86_64
- Chunking: `--chunk-type id_hash --total-chunks 3 --this-chunk 3`
- Runner semantics: upstream `wpt run servo`, `--processes=12`, no timeout multiplier
- Run start/end timestamps in report: `1796519639836` to `1796534527656`

## Artifacts

- Compressed raw wptreport: <https://app.devin.ai/attachments/3a580bfa-bcc8-46ec-ad41-1fa98cbce209/wptfyi-wptreport.json.zst>
- Original gzip upload from the Windows lane: <https://app.devin.ai/attachments/97a0e13f-ed4b-4961-af33-8e846e40194f/wptfyi-wptreport.json.gz>
- Aggregate summary JSON: <https://app.devin.ai/attachments/73eb53d5-56f2-4536-b989-b7a77239d0ce/summary.json>
- Compact wpt.fyi-shaped summary-v2 JSON: <https://app.devin.ai/attachments/38614b02-59e8-4158-948b-63c041a08639/summary-v2.json>
- SHA-256 manifest: <https://app.devin.ai/attachments/8c47cbb1-3b0c-4624-afcf-c898bc0749df/SHA256SUMS>
- Runner stderr: <https://app.devin.ai/attachments/1da9c75b-33f0-436b-b479-94a5df3f3e49/wptfyi-stderr.log>

SHA-256 of the uncompressed raw report:
`666fe617b0b3d63ec5b9a28d5faf40ab4d0217468ec73148332565e7341837bf`.
SHA-256 of the compressed raw report:
`1856dcb59049a9921a9d71ee7267f9e2e672d093a4fd811a29b52b424b04f617`.
