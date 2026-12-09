# Full WPT shard 3 result — Windows lane (2026-12-09 re-aggregate)

Shard 3 of the coordinated three-lane full-corpus re-measurement completed on
2026-12-09. Same methodology as the 2026-12-05 aggregate (`SHARDS.md`); pinned
engine commit `60dd3f85d5` (feather-engine tip at assignment), regenerated
checkout-local manifest.

## Result

| Metric | 2026-12-09 | 2026-12-06 | Delta |
| --- | ---: | ---: | ---: |
| Test files reported | 42,542 | 42,378 | +164 |
| Subtests passed | 547,817 / 598,094 | 499,305 / 550,071 | — |
| Subtest pass rate | **91.594%** | 90.771% | **+0.82pp** |
| Fully passing test files | 30,820 / 42,542 | 30,680 / 42,378 | — |
| Strict file pass rate | **72.4461%** | 72.3961% | +0.05pp |
| Harness-status passing files (`OK`/`PASS`) | 35,687 / 42,542 | 35,512 / 42,378 | +175 |
| Wall-clock duration | 12,323s (3h 25m) | 14,888s (4h 8m) | −17% |

File-status counts: `OK` 29,195; `PASS` 6,492; `FAIL` 3,917; `TIMEOUT` 1,994;
`ERROR` 726; `CRASH` 191; `SKIP` 27.

Subtest-status counts: `PASS` 547,817; `FAIL` 46,809; `ERROR` 1,610;
`NOTRUN` 1,116; `TIMEOUT` 694; `PRECONDITION_FAILED` 48.

Upstream Servo scoreboard comparison (from SHARDS.md, 2026-12-05): 90.83%
subtests, ~71.5–72.2% files. feather-engine at 60dd3f85d5 measures ABOVE
upstream on both headline axes on this lane.

Notable deltas vs the Dec 6 run: CRASH count down 253 → 191 (−25%, consistent
with the week's stability merges); subtest pass rate up nearly a full point.

## Measurement identity

- Engine binary version: `Servo 0.9.0-60dd3f85d5d`
- Engine commit: `60dd3f85d5d7c357ac44f65658aaa13c7442b725` (pinned feather-engine tip)
- Platform: Windows Server 10.0.20348 x86_64
- Chunking: `--chunk-type id_hash --total-chunks 3 --this-chunk 3`
- Report artifact: `wptfyi-wptreport.json` (92.3MB raw, valid JSON, complete structure)
- stderr artifact: benign module/tty warnings only (301 bytes)

## Environment notes for reproducing Windows shards

Two Windows-specific environment requirements discovered this run:

1. servoshell.exe requires the gstreamer dll directory in PATH or it fails to
   start with status 3221225595 (0xC000007B) — silent spawn failure in the wpt
   harness. The shard command must export PATH with the gst bin dir prepended.
2. `web-platform.test` hosts entries are not present on a fresh Windows machine;
   `python tests/wpt/tests/wpt make-hosts-file` output must be appended to
   C:\Windows\System32\drivers\etc\hosts before the run.
