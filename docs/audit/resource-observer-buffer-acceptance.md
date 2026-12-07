# Resource observer delivery independent of timeline capacity

## Finding
Performance::queue_entry returned before observer notification when Resource Timing placed an entry in its secondary buffer. The Performance Timeline queueing algorithm delivers to interested observers independently of primary-buffer capacity (https://w3c.github.io/performance-timeline/#queue-a-performanceentry). Resource Timing's primary/secondary admission is separate (https://w3c.github.io/resource-timing/#sec-extensions-performance-interface).

The patch queues live observer delivery once before checking primary-buffer admission. Secondary replay still only moves entries into the timeline. No resource timing capacity is increased and no test expectations change. This is a compatibility fix, not a claim of reduced RAM; applications receiving previously lost notifications may do additional work.

## Native acceptance
- Build a clean baseline and PR release with the same toolchain, WPT corpus, preferences and platform. Copy the new regression test to the baseline worktree too.
- From each worktree run:
  `python3 tests/wpt/tests/wpt run --yes --headless --processes=1 --binary /absolute/path/to/servoshell --log-wptreport /absolute/path/to/unique-report.json servo resource-timing/feather-observer-zero-buffer.html`
  Use the matching executable/Python launcher on Windows. The new test must deliver the target resource to the observer even at size zero while getEntriesByName remains empty. An observer timeout is not a pass.
- Run the full resource-timing, performance-timeline and user-timing suites. Exercise buffered/nonbuffered observer registration, multiple observers, takeRecords/disconnect, primary size 1/full, clearing the buffer, increasing the size in the buffer-full handler, and secondary replay. Observe each target resource exactly once; verify no duplicate observer delivery on replay.
- In a visible Feather build, test a local high-volume fetch fixture and inspect callback counts, resource timeline capacity, CPU, memory and task latency. Test iframe removal and navigation, but do not treat this patch as a fix for all teardown retention.
- Save raw reports and compare stable identities. Do not claim a compatibility or memory delta without native measurements.

## Evidence
Exact source changes and regression fixture authored; JavaScript syntax checked. The attempted Chromium reference run was blocked by the environment's local navigation policy (ERR_BLOCKED_BY_ADMINISTRATOR). Native Rust build and WPT pending.
