# inc-521 validation — InputEvent target ranges (servo#1259)

Measurement-only validation of Dots' inc-521 implementation by the linux lane, per coordinator routing. Zero implementation ownership.

## Provenance

- Implementation under test: branch `dot/inc-521-inputevent-target-ranges` @ 37f48d3a375 (PR servo#1259), based on 93dd10473ba (post-#1257 tip).
- Baseline: inc-520 input-events capture @ 71d19f54248 (in-tree at `docs/audit/inc-520/`).
- Binary: `target/release/servoshell` release build of the PR head, linux x86_64. Build finished clean — **0 errors**; no warnings reference any file touched by the PR diff (compile diagnostics extracted from the full build log; the script crate's pre-existing warning population is unchanged in character).
- Harness: `./mach test-wpt --release --log-raw --log-wptreport tests/wpt/tests/input-events/` — identical invocation to the baseline.

## Revision-mismatch handling

`run_info.revision` is the engine commit sha, so a cross-commit comparison can never match revisions. The comparator (`wpt-compare.py`, preserved here) explicitly does not require revision equality: it reports both revisions and compares strictly by test path + subtest name. This is the documented handling the coordinator asked for.

## Headline deltas (subtest level, before -> after)

| status | before | after | delta |
|---|---|---|---|
| PASS | 1310 | 2266 | **+956** |
| FAIL | 1998 | 1040 | **-958** |
| TIMEOUT | 1 | 2 | +1 |
| NOTRUN | 0 | 1 | +1 |

- Transitions: **957 FAIL->PASS**, 1 FAIL->TIMEOUT, 1 PASS->NOTRUN.
- target-range-related failure messages: **1484 -> 526** (-958). The missing-target-range population converts exactly as the coordinator's success criterion predicted.

## Regressions (deterministic — reproduced in isolation)

Both in `/input-events/input-events-get-target-ranges.html`:

1. `FAIL->TIMEOUT` — "Actions other than deletion should have current selection as target ranges." Baseline failed fast with `assert_equals: expected 1 but got 0`; post-PR the subtest **hangs** (harness TIMEOUT, reproducible in a single-file rerun — see `get-target-ranges-rerun.json`). Likely the test now gets a non-empty target range and proceeds into an event wait that never fires — the implementation now partially satisfies this path but misses an event or a second-range update.
2. `PASS->NOTRUN` — "Textarea should have empty target range." Almost certainly cascade damage: the preceding subtest's TIMEOUT aborts the remainder of the file. Expected to recover when regression 1 is fixed; flagged separately in case it isn't.

Unchanged nearby signal: subtest 1 "getTargetRanges() returns correct range and cleared after dispatch" fails identically before/after (`expected "deleteWordBackward" but got "deleteContentBackward"`) — an inputType-string defect the PR does not touch.

## Artifacts

- `input-events-report.json` — full wptreport of the validation run
- `input-events-raw.log.gz` — gzipped raw mozlog
- `comparator-output.txt` — full before/after comparison incl. the complete fix list
- `get-target-ranges-rerun.json` — isolated single-file rerun proving the TIMEOUT is deterministic
- `wpt-compare.py` — the comparator
