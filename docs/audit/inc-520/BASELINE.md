# inc-520 native WPT baseline — editing/selection/input-events/svg

Captured for the editing/svg implementation arc (Dots). Measurement-only infrastructure assistance from the linux lane per coordinator routing.

## Provenance

- Binary: `target/release/servoshell` built from commit 26a2f0efacc (the vendored-webrender PR head), tree-identical to feather-engine tip 71d19f54248 post-merge. Zero unmerged-work surface for these directories: no editing/svg/input/selection code was touched by any in-flight lane work (crash/webrender/writing-mode).
- Harness: `./mach test-wpt --release --log-raw <d>-raw.log --log-wptreport <d>-report.json tests/wpt/tests/<d>/`
- Date: 2026-12-10, linux x86_64, headless.

## Headline counts (wptreport JSON)

| directory | total results | OK | PASS | FAIL | ERROR | TIMEOUT |
|---|---|---|---|---|---|---|
| selection | 235 | 171 | 55 | 6 | 1 | 2 |
| input-events | 35 | 33 | 1 | 0 | 0 | 1 |
| svg | 1615 | 543 | 329 | 426 | 253 | 64 |
| editing | 898 | 621 | 154 | 1 | 7 (+100 CRASH) | 15 |

Note on editing: 100 CRASH harness statuses — content-process deaths during the run; the sites/memory pressure of the editing suite. Dots should treat crash-adjacent tests as unstable baseline. Subtest detail in the JSON.

Note: wptreport `results[].status` is the harness-level test status (OK = harness completed; PASS/FAIL apply to reftest/testharness assertions). Subtest-level detail is in the JSON reports; per-test comparator output is in the gzipped raw mozlog streams.

## Artifacts

- `<d>-report.json` — wptreport JSON per directory
- `<d>-raw.log.gz` — gzipped raw mozlog per directory
- `provenance.txt` — commit hashes and binary provenance
