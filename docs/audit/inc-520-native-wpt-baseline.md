# inc-520 — Native WPT baseline (capture pending)

**Owner:** Dots, reserved increments 520–539. **Status: BLOCKED — native reports not captured.**
**Date:** 2026-12-10. Verified engine tip at preparation: `8d776445f90f85004447cc9b7d0773e6e299de1b`.

## Scope and evidence

PR #1252 is approved by the coordinator, marked ready, and supplies the outcome comparison utility. Its 1,434 tracked expectation files are not failing assertions. Do not infer a baseline or prioritize a mechanism from their count alone. Do not start engine behavior changes until the measured baseline is available.

The current Dots runtime has git, clang and Python, but no rustc/cargo or engine checkout; git ls-remote against the fork fails DNS resolution. The repository has a Linux WPT workflow definition, but the connector returned no runs for feather-engine and no artifacts. The GitHub connector does not expose workflow dispatch. The coordinator confirms an existing native Linux builder. Access to that builder or a native capture from it is the outstanding dependency.

## Capture procedure on the configured Linux builder

After #1252 is merged, from an existing fork checkout, use a separate, detached, clean worktree of the then-current feather-engine tip. Keep the artifact directory outside the checkout. The following is a proposed runbook, not an executed result. Use the same build profile, process count and harness configuration for subsequent candidates; record any deviations.

```bash
set -euo pipefail
git fetch origin feather-engine
sha=$(git rev-parse origin/feather-engine)
out=$(mktemp -d "${TMPDIR:-/tmp}/feather-inc520.XXXXXXXX")
git worktree add --detach "$out/checkout" "$sha"
cd "$out/checkout"
mkdir "$out/reports"
reports="$out/reports"
test -z "$(git status --porcelain)"
test -f etc/wpt-compare.py  # #1252 merged
{
  printf 'engine_commit=%s\n' "$sha"
  printf 'wpt_tree=%s\n' "$(git rev-parse HEAD:tests/wpt/tests)"
  printf 'metadata_tree=%s\n' "$(git rev-parse HEAD:tests/wpt/meta)"
  printf 'profile=release\nprocesses=1\ntimeout_multiplier=2\n'
  uname -a
  rustc -Vv
  cargo -V
  python3 --version
} > "$reports/provenance.txt"
./mach build --locked --profile release 2>&1 | tee "$reports/build.log"
./mach test-wpt --help > "$reports/harness-help.txt"
python3 etc/wpt-compare.py --self-test > "$reports/comparator-self-test.log" 2>&1
sha256sum etc/wpt-compare.py > "$reports/comparator.sha256"
for suite in editing selection input-events svg; do
  if ./mach test-wpt --profile release --processes 1 --timeout-multiplier 2 \
      --log-wptreport "$reports/$suite.json" --log-raw "$reports/$suite.raw.log" \
      "$suite/" > "$reports/$suite.console.log" 2>&1; then
    rc=0
  else
    rc=$?
  fi
  printf '%s\t%s\n' "$suite" "$rc" >> "$reports/harness-exit.tsv"
  test -s "$reports/$suite.json" && test -s "$reports/$suite.raw.log" || {
    echo "Missing report for $suite; capture is incomplete" >&2
    exit 2
  }
  # Self-comparison here is used only to tally actual statuses and hash the
  # report, NOT to certify conformance or the completeness of the run.
  if python3 etc/wpt-compare.py --baseline "$reports/$suite.json" \
      --candidate "$reports/$suite.json" --baseline-commit "$sha" \
      --candidate-commit "$sha" > "$reports/$suite.summary.json"; then
    compare_rc=0
  else
    compare_rc=$?
  fi
  printf '%s\t%s\n' "$suite" "$compare_rc" >> "$reports/comparator-exit.tsv"
  test "$compare_rc" -ne 2 || exit 2
done
git diff --exit-code HEAD
(cd "$reports" && sha256sum -- *.json *.log *.txt *.tsv comparator.sha256 > SHA256SUMS)
printf 'Artifact directory: %s\n' "$reports"
```

Do not use `--update-expectations`, edit tests, sync WPT from upstream, or force harness success. A nonzero WPT exit is evidence, not necessarily an infrastructure failure. Verify suite-end events, intended test inventory and run-info; check crashes, timeouts, skips and partial harness executions against raw logs before calling the baseline complete. Re-run incomplete or unstable captures. The single-process configuration is a conservative proposed default, not a claim that it matches earlier fleet runs.

## Result table — populate only from native reports

| Directory | PASS subtests | FAIL subtests | Other subtest statuses | Test-level statuses | Report SHA-256 |
|---|---:|---:|---|---|---|
| editing/ | Pending | Pending | Pending | Pending | Pending |
| selection/ | Pending | Pending | Pending | Pending | Pending |
| input-events/ | Pending | Pending | Pending | Pending | Pending |
| svg/ | Pending | Pending | Pending | Pending | Pending |

Use the comparator's baseline.subtest_statuses for reported assertion tallies. Separate completed testharness results from partial assertion results in failed harnesses; preserve raw counts and qualify any denominator. Report test-level PASS/FAIL (e.g. reftests) separately from assertion PASS/FAIL. Do not count skipped or unreported assertions as passing. Report identity and coverage differences, and group the completed editing failures by mechanism using actual test IDs/subtest names.

## Acceptance gate

Record exact commit, WPT tree, report hashes, environment, command lines, run outcome and artifact location. Publish four per-directory actual counts plus mechanism clusters; only then mark inc-520 complete and select inc-521. Native execution/validation assistance does not transfer editing or SVG implementation ownership.

No native build or WPT result is claimed by this preparation commit. No engine code, test expectations, workflow permissions, or other repository changed.
