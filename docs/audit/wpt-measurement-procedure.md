# Full WPT measurement procedure

The canonical procedure for campaign-scale WPT measurements of this fork, distilled from
the inc-524 through inc-528 measurement series. Following it exactly is what makes two
measurements comparable; deviating from it invalidates cross-measurement comparisons in
ways that are expensive to discover after the fact (see inc-528's methodology-divergence
disclosure).

## 1. Pin the binary

```
git rev-parse feather-engine   # record this commit as the pin
SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always python3 ./mach build --release
cp target/release/servoshell ~/wltest/pin-<inc>/servoshell
sha256sum ~/wltest/pin-<inc>/servoshell   # record in the audit
```

The measurement must run the pinned binary (`--binary`), never a moving build. Test files
and the manifest come from the working tree, so do not change branches or sync upstream
WPT between the pin and the measurement.

## 2. Harness invocation — one entry point, always

Use `./mach test-wpt`. Do not invoke `tests/wpt/tests/wpt run` directly: the raw
wptrunner entry point bypasses servo's `include.ini` and metadata tree, which changes
the measured population (test262 in/out, `_mozilla`/`_webgl` in/out) and drops all ini
expectations — including upstream `disabled:` markers, which then surface as phantom
SKIP regressions in comparison. inc-527 used the raw entry point and inc-528 paid for
the divergence: only the file intersection of the two runs was comparable.

Driver shape (3 shards serially):

```
python3 ./mach test-wpt --release \
    --total-chunks 3 --this-chunk $N \
    --processes 6 \
    --log-wptreport $OUT/shard-$N-of-3/wptfyi-wptreport.json \
    --binary ~/wltest/pin-<inc>/servoshell
```

- `--processes 6` on the 8-core box. Do not raise it for speed: crash cascades scale
  with parallelism and inflate victim-artifact noise (inc-527 at 12 had visibly more
  crash artifacts than inc-528 at 6 on the same files).
- Shards run serially, never in parallel — overlapping harnesses cross-contaminate
  (fixed ports, shared load).

## 3. Box discipline

- The box must be otherwise idle. Heavy compile work during a measurement measurably
  inflates crash/timeout artifacts (inc-525's finding). If compile work cannot be
  avoided, cap it (`CARGO_BUILD_JOBS=2`) and disclose the overlap window in the audit.
- Expect ~2-2.5 hours per shard at `--processes 6`; ~6.5-7 hours total.
- Post-stability-crash-fix measurements are slower than pre-fix ones because files that
  used to crash-fast now run their full duration. Do not compare wall times across that
  boundary.

## 4. Negative-delta validation — the isolation protocol

Any file that loses subtests versus the baseline is untrusted until re-measured in
isolation with the exact pinned binary:

```
python3 ./mach test-wpt --release /path/to/file.html \
    --processes 2 --binary ~/wltest/pin-<inc>/servoshell --log-raw /tmp/iso.log
```

A crash cluster that passes clean in isolation is a victim artifact (another file's
panic aborted the shared browser process mid-file in the full run), not a product
regression. Every negative delta >= ~100 subtests gets a verdict line in the audit;
the audit ships only when every negative is verdicted. Known non-product causes of
negative deltas: victim artifacts, upstream `disabled:` metadata honored by mach
(SKIP), upstream test-content drift between measurements.

## 5. Comparison methodology

- Compare on the **file intersection** of the two runs unless you have verified the
  populations are identical. Suite-wide totals are only comparable when the harness
  invocation and the tree state are identical.
- Dedupe by test path keeping the first result, except that a harness-level
  ERROR/CRASH/TIMEOUT result may be replaced by a later valid one (wptrunner emits
  duplicate rows across browser restarts).
- Report subtests-passed deltas per top-level suite plus a verdicted table of every
  large negative. Report file-level status counts on the same intersection.
- wptreport subtests can contain duplicate names for data-driven variants — tooling
  keyed on subtest name must occurrence-index.

## 6. Update-wpt is not broken

`./mach update-wpt <log>` regenerates ini metadata correctly from a mozlog raw log.
Its silence is suppressed output, not failure (the #1413 visibility patch prints a
file-change summary at completion). Hand-written scripted ini surgery is unnecessary;
regenerate expectations with update-wpt in the same PR as the behavior change.
