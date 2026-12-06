# Full WPT shard 1 result — Linux lane

Shard 1 of the coordinated three-lane full-corpus measurement completed on
2026-12-06. See `SHARDS.md` for the shard definitions, commands, and aggregate
methodology.

## Result

| Metric | Value |
| --- | ---: |
| Test files reported | 42,546 |
| Subtests passed | 588,794 / 636,761 |
| Subtest pass rate | 92.467% |
| Fully passing test files | 30,650 / 42,546 |
| Strict file pass rate | 72.0397% |
| Harness-status passing files (`OK`/`PASS`) | 35,402 / 42,546 |
| Wall-clock duration | 14,272.406s (3h 57m 52s) |

File-status counts: `OK` 29,200; `PASS` 6,202; `FAIL` 4,307; `TIMEOUT` 1,894;
`ERROR` 701; `CRASH` 202; `SKIP` 27; empty status 12; `PRECONDITION_FAILED` 1.

Subtest-status counts: `PASS` 588,794; `FAIL` 44,368; `ERROR` 2,428;
`NOTRUN` 739; `TIMEOUT` 405; `PRECONDITION_FAILED` 27.

## Coverage validation

The exact shard invocation's `--list-tests` output contains 42,803 tests. The
report contains 42,546 unique rows, with no duplicates and no extra tests. All
257 unreported tests are unsupported print tests or `*/aamtests/*.py`
accessibility-driver tests, so coverage is complete for the runnable corpus in
this product configuration.

The runner exited 64 because wptrunner observed at least one critical log. The
low-log shard configuration intentionally discarded verbose stdout, so the exact
critical message is unavailable. The final report is complete valid JSON and is
not treated as invalid merely because of this exit code.

## Measurement identity

- Engine binary version: `Servo 0.9.0-62ae22c7a4b`
- Engine commit: `62ae22c7a4b2`
- Platform: Linux x86_64, Ubuntu 22.04
- Chunking: `--chunk-type id_hash --total-chunks 3 --this-chunk 1`
- Runner semantics: upstream `wpt run servo`, `--processes=12`, no timeout multiplier
- Run start/end timestamps in report: `1796515417647` to `1796529690053`

## Artifacts

- Compressed raw wptreport: <https://app.devin.ai/attachments/1cf46e97-f849-4882-a2a2-d850274d8180/wptfyi-wptreport.json.zst>
- Aggregate summary JSON: <https://app.devin.ai/attachments/6edea7c6-eeca-4892-a9e7-b0ce1a60d130/summary.json>
- Compact wpt.fyi-shaped summary-v2 JSON: <https://app.devin.ai/attachments/19d2a06c-68fe-4b24-b7b6-3be618a71722/summary-v2.json>
- SHA-256 manifest: <https://app.devin.ai/attachments/fac0d9fa-0392-4af5-9975-67c9881ebec6/SHA256SUMS>

SHA-256 of the uncompressed raw report:
`30a56759521dc03660b7e0d4144c4cb748b4d6cd7dabcbce5fd6a396baffd395`.
SHA-256 of the compressed raw report:
`d6b3a68f3d2d0b0c92fdc25aaa2d5224139398b1b1118f254045421321ac5b9c`.
