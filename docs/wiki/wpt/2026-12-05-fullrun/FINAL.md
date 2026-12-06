# Full-corpus WPT aggregate — 2026-12-05/06

This is the final aggregate for the coordinated three-shard full-corpus WPT
measurement of the `feather-engine` fork at engine commit
`62ae22c7a4b24482454532a74172f1739f00382f`. See `SHARDS.md` for methodology and
the shard records `SHARD1.md`, `SHARD2.md`, and `SHARD3.md` for per-lane
validation and artifacts.

## Headline result

| Metric | feather-engine aggregate | upstream Servo reference (Dec 5) | Delta |
| --- | ---: | ---: | ---: |
| Subtests passed | **1,716,224 / 1,865,276** | — | — |
| Subtest pass rate | **92.0091%** | 90.83% | **+1.1791 percentage points** |
| Fully passing test files | **91,759 / 127,443** | — | — |
| Strict file pass rate | **72.0000%** | 71.5% | **+0.5000 percentage points** |
| Harness-status passing files (`OK`/`PASS`) | 106,166 / 127,443 (83.3047%) | — | — |

The strict file rate counts a file only when its harness status is `OK`/`PASS`
and every listed subtest is `PASS`. Empty subtest arrays count as fully passing
when the harness status is `OK`/`PASS`, matching the aggregation script.

## Aggregate details

File-status counts: `OK` 87,453; `PASS` 18,713; `FAIL` 12,712; `TIMEOUT` 5,629;
`ERROR` 2,249; `CRASH` 593; `SKIP` 81; empty status 12; `PRECONDITION_FAILED` 1.

Subtest-status counts: `PASS` 1,716,224; `FAIL` 137,646; `ERROR` 7,018;
`NOTRUN` 2,776; `TIMEOUT` 1,498; `PRECONDITION_FAILED` 114.

The aggregate contains 127,443 unique test files. Pairwise shard overlap is
zero, and the union is exactly the sum of the three validated shard result sets.
Per-shard coverage validation found that every omitted listed test is an
unsupported print test or accessibility-driver-only test; therefore coverage is
complete for the runnable corpus in these product configurations.

## Measurement identity and caveats

- Engine commit: `62ae22c7a4b24482454532a74172f1739f00382f`
- Reported browser versions: `Servo 0.9.0-62ae22c7a4b` / `Servo 0.9.0-62ae22c7a`
- Runner semantics: upstream `wpt run servo`, `--processes=12`, no timeout multiplier
- Chunking: deterministic complete non-overlapping `--chunk-type id_hash --total-chunks 3`
- Shard 1: Linux x86_64, 42,546 files
- Shard 2: macOS arm64, 42,519 files
- Shard 3: Windows x86_64, 42,378 files
- Parallel wall-clock span from first shard start to final shard end:
  19,110.009s (5h 18m 30s)

Because the approved three-lane shard plan distributed tests across operating
systems, this is a cross-platform aggregate rather than a single-platform
wpt.fyi operating-system row. All shards used the same pinned engine commit,
upstream runner semantics, deterministic non-overlapping test assignment, and
one result per test file. Platform-dependent behavior is therefore part of the
measured result.

## Aggregation artifacts

- Aggregate summary JSON: <https://app.devin.ai/attachments/a33d905a-7f4a-4e0e-847a-8f57df9df27e/aggregate-summary.json>
- Compact wpt.fyi-shaped summary-v2 JSON: <https://app.devin.ai/attachments/a8dabcc7-2b17-415a-a614-8dc0270a0910/aggregate-summary-v2.json>
- Aggregate SHA-256 manifest: <https://app.devin.ai/attachments/f1afcf71-6316-4d12-88f8-e4cae91ca2d0/aggregate-SHA256SUMS>

SHA-256 of `aggregate-summary.json`:
`c063d4e6459ad16d4e958b0b921fbed5a65e5b4c7c063603058b48c9be621e78`.
SHA-256 of `aggregate-summary-v2.json`:
`92a254a50e08e5f1aff14bc84be6e099d280125ca8a3e2fadbf82921f751d43a`.

## Reproduction

From this directory, after downloading and decompressing the three raw shard
reports:

```sh
python3 summarize_wpt.py \
  shard-1-of-3/wptfyi-wptreport.json \
  shard-2-of-3/wptfyi-wptreport.json \
  shard-3-of-3/wptfyi-wptreport.json \
  > aggregate-summary.json

python3 wptreport_to_summary_v2.py \
  shard-1-of-3/wptfyi-wptreport.json \
  shard-2-of-3/wptfyi-wptreport.json \
  shard-3-of-3/wptfyi-wptreport.json \
  > aggregate-summary-v2.json
```
