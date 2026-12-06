# 2026-12-05 full-corpus WPT shard plan

This is the coordination point for the three-lane full-corpus measurement of
`feather-engine`. The target comparison is upstream Servo's wpt.fyi-style
scoreboard shape: total passing subtests / total subtests, plus the strict rate
of test files whose subtests all pass.

## Measurement identity

- Engine commit: `62ae22c7a4b2` (`animations: apply finished script timing (#981)`)
- Binary: release `servoshell` built from that commit
  - Linux reference sha256: `98e3415df61a4ad65c8f7bc6b0330cee77e2175e3b1550735664917e2367a8a6`
- WPT corpus: `tests/wpt/tests` at the same checkout; do not use Servo expectation metadata
- Runner semantics: upstream `wpt run servo`, matching `tools/ci/taskcluster-run.py`
- Parallelism per lane: `--processes=12` (upstream's hardcoded Servo value)
- Timeout multiplier: none (upstream scoreboard default)
- Chunking: `--chunk-type id_hash --total-chunks 3`; deterministic and non-overlapping
- Logging: mach logging disabled; pytest stdout discarded; no raw structured log
- Scheduling: `nice -n 10` where supported so interactive lane work is not starved

`id_hash` assigns each test by `md5(test.id) % 3`. Expected shard sizes based on
the upstream summary key set are approximately:

| Shard | Assignment | Estimated tests |
| --- | --- | ---: |
| 1 | Linux lane | 42,694 |
| 2 | Mac lane | 42,578 |
| 3 | Windows lane | 42,396 |

Only one shard may run on a machine because WPT uses fixed server ports.

## Lane setup

Each lane must use the same engine commit. If an up-to-date release build already
exists for that commit, use it; otherwise build it first. Do not overwrite or
rebuild the binary while a shard is running.

Linux example:

```bash
cd ~/repos/servo
git fetch origin
git checkout 62ae22c7a4b2
SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always ./mach build --release
```

Generate the checkout-local manifest once per lane (this avoids downloading a
mismatched upstream manifest):

```bash
cd ~/repos/servo
OUT="$HOME/wltest/full-wpt-2026-12-05/shared"
mkdir -p "$OUT"
python3 tests/wpt/tests/wpt manifest \
  --tests-root tests/wpt/tests \
  --path "$OUT/upstream-MANIFEST.json" \
  --rebuild --no-download
```

## Shard 1 — Linux lane

```bash
cd ~/repos/servo
OUT="$HOME/wltest/full-wpt-2026-12-05/shard-1-of-3"
mkdir -p "$OUT"
export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,alsasink:NONE,jacksink:NONE,fakesink:MAX
export RUST_BACKTRACE=1 RUST_LOG=error
nice -n 10 python3 tests/wpt/tests/wpt run \
  --no-manifest-download \
  --manifest "$HOME/wltest/full-wpt-2026-12-05/shared/upstream-MANIFEST.json" \
  -y --no-pause --no-restart-on-unexpected --install-fonts --verify-log-full \
  --processes=12 --binary target/release/servoshell --headless \
  --no-fail-on-unexpected \
  --total-chunks 3 --this-chunk 1 --chunk-type id_hash \
  --log-wptreport "$OUT/wptfyi-wptreport.json" \
  servo >/dev/null 2>"$OUT/wptfyi-stderr.log"
printf '%s\n' "$OUT/wptfyi-wptreport.json"
```

## Shard 2 — Mac lane

```bash
cd ~/repos/servo
OUT="$HOME/wltest/full-wpt-2026-12-05/shard-2-of-3"
mkdir -p "$OUT"
export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,alsasink:NONE,jacksink:NONE,fakesink:MAX
export RUST_BACKTRACE=1 RUST_LOG=error
nice -n 10 python3 tests/wpt/tests/wpt run \
  --no-manifest-download \
  --manifest "$HOME/wltest/full-wpt-2026-12-05/shared/upstream-MANIFEST.json" \
  -y --no-pause --no-restart-on-unexpected --install-fonts --verify-log-full \
  --processes=12 --binary target/release/servoshell --headless \
  --no-fail-on-unexpected \
  --total-chunks 3 --this-chunk 2 --chunk-type id_hash \
  --log-wptreport "$OUT/wptfyi-wptreport.json" \
  servo >/dev/null 2>"$OUT/wptfyi-stderr.log"
printf '%s\n' "$OUT/wptfyi-wptreport.json"
```

## Shard 3 — Windows lane

On Windows, use the corresponding release binary path and Python launcher. If
the lane is running through a POSIX-like shell with `nice`, keep the same
`nice -n 10` form; otherwise start the process at below-normal priority by the
platform-appropriate mechanism. The exact shard arguments must not change:

```bash
cd ~/repos/servo
OUT="$HOME/wltest/full-wpt-2026-12-05/shard-3-of-3"
mkdir -p "$OUT"
export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,alsasink:NONE,jacksink:NONE,fakesink:MAX
export RUST_BACKTRACE=1 RUST_LOG=error
python3 tests/wpt/tests/wpt run \
  --no-manifest-download \
  --manifest "$HOME/wltest/full-wpt-2026-12-05/shared/upstream-MANIFEST.json" \
  -y --no-pause --no-restart-on-unexpected --install-fonts --verify-log-full \
  --processes=12 --binary target/release/servoshell.exe --headless \
  --no-fail-on-unexpected \
  --total-chunks 3 --this-chunk 3 --chunk-type id_hash \
  --log-wptreport "$OUT/wptfyi-wptreport.json" \
  servo >/dev/null 2>"$OUT/wptfyi-stderr.log"
printf '%s\n' "$OUT/wptfyi-wptreport.json"
```

## Completion and aggregation

Each lane must preserve these files after completion:

- `shard-N-of-3/wptfyi-wptreport.json` — required raw result artifact
- `shard-N-of-3/wptfyi-stderr.log` — small diagnostic artifact; stdout is discarded because wdspec pytest failure output is inherently verbose
- the exact binary commit/platform used

Copy all three `wptfyi-wptreport.json` files onto the Linux aggregation lane,
then run:

```bash
cd ~/repos/servo
python3 docs/wiki/wpt/2026-12-05-fullrun/summarize_wpt.py \
  shard-1-of-3/wptfyi-wptreport.json \
  shard-2-of-3/wptfyi-wptreport.json \
  shard-3-of-3/wptfyi-wptreport.json \
  > docs/wiki/wpt/2026-12-05-fullrun/summary.json
python3 docs/wiki/wpt/2026-12-05-fullrun/wptreport_to_summary_v2.py \
  shard-1-of-3/wptfyi-wptreport.json \
  shard-2-of-3/wptfyi-wptreport.json \
  shard-3-of-3/wptfyi-wptreport.json \
  > docs/wiki/wpt/2026-12-05-fullrun/summary-v2.json
```

Headline metrics are `subtests_passed/subtests_total` and strict
`test_files_fully_passing/test_files_total` from `summary.json`. Upstream Servo
comparison on 2026-12-05: 90.83% subtests and about 71.5–72.2% files.

Platform caveat: the scoreboard-comparable upstream measurement is a Linux
run. If the Mac/Windows lanes execute on those native platforms rather than
Linux-compatible environments, platform must be recorded beside the shard
results; the aggregate remains useful as a fork measurement but is not a pure
Linux scoreboard submission.
