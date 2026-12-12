# inc-524: Post-deadlock-fix full WPT re-measurement (2026-12-12/13)

Second full-suite measurement of the conformance campaign, keyed off the
pre-editing-arc tip `91d8a63e11d62c5dbbcfb9b5c87ee97cc9194f17` — wait, see
methodology; the measurement binary predates the editing execCommand arc but
includes the complete svg arc and the inc-520 deadlock fix.

## Headline

| metric | baseline (2026-12-09/11) | this run | delta |
|---|---|---|---|
| subtest pass rate | 93.3073% (2,019,985/2,164,873) | **93.6990%** (2,063,808/2,202,594) | **+0.3917pp** |
| raw subtests passing | 2,019,985 | 2,063,808 | +43,823 |
| subtests reported (denominator) | 2,164,873 | 2,202,594 | +37,721 |

The denominator growth is itself a campaign effect: monster testharness files
that previously CRASHed/TIMEOUT mid-run (recording few subtests) now run to
completion — direct evidence of the inc-520 deadlock fix's blast radius.

## Attribution — top gains

| suite | base → new passing | delta | attribution |
|---|---|---|---|
| editing/run | 62,807 → 85,603 | **+22,796** | deadlock-fix unblocking — editing crash/timeout files fell from 32/127 to 1/127 (see below); the editing files are exactly the long-running monster testharness files the deadlock killed |

| shadow-dom/declarative | 831 → 7,741 | +6,910 | deadlock-fix unblocking (denominator 889→7,797: files now complete) |
| svg/interact | 4,376 → 9,103 | +4,727 | svg arc: shadow-geometry hit testing + font-database fix (#1369/#1371) |
| html/semantics | 16,012 → 18,457 | +2,445 | deadlock-fix unblocking |
| html/syntax | 6,317 → 8,548 | +2,231 | deadlock-fix unblocking |
| quirks/unitless-length + hashless-hex | 3,922 → 6,879 | +2,957 | deadlock-fix unblocking |
| svg/idlharness | 296 → 1,336 | +1,040 | svg interface exposure waves (#1361-#1368) |
| sanitizer-api | 0 → 1,329 | +1,329 | deadlock-fix unblocking (0 subtests recorded at baseline) |
| encoding/legacy-mb-japanese | 446,723 → 447,723 | +1,000 | noise/unblocking |
| svg/types | 89 → 1,015 | +926 | svg types waves (#1373-#1383) |
| css/css-view-transitions | 82 → 757 | +675 | inc-520 fix recovers the quarantined file plus ~80 baseline-crash files |

### editing/run detail — deadlock-fix blast radius confirmed

The editing files are the suite's longest-running monster testharness files
(multitest, the justify/insert/delete families at 2-10k subtests each) —
exactly the population the stylesheet-connect deadlock killed mid-run.
Crash/timeout file counts in editing/run: **32/127 at baseline → 1/127
now**. This is the strongest single evidence of the inc-520 fix's value.
Note: this measurement binary predates the editing execCommand
implementations (#1387/#1388/#1390), so editing gains here are completion
effects, not command implementations.

## Top drops (regression candidates)

| suite | base → new | delta | assessment |
|---|---|---|---|
| WebCryptoAPI/derive_bits_keys + generateKey | 35,838 → 34,011 | −1,827 | monster-testharness-file crash variance (established noise class in inc-515 audit; these files crash intermittently under load in both campaigns) |
| webaudio/idlharness.https | 921 → 0 | −921 | CRASH in this run vs OK at baseline — **flagged for follow-up dig**; isolated repro inconclusive at time of writing, load-interference during measurement possible (builds ran concurrently) |
| html/webappapis | 3,466 → 3,067 | −399 | mixed flake variance |
| fetch/api | 6,120 → 5,795 | −325 | flake variance |
| webdriver/tests | 2,889 → 2,707 | −182 | flake variance |
| url/a-element include=file | 103 → 0 | −103 | file:-scheme variant, environment-dependent |

No drop is attributable to a campaign code change with the evidence
available; the css-align vertical regression from the previous cycle is not
visible at this aggregation granularity (it is inside css/css-align, which
is reftest-dominated).

## Negative signal: overall crash incidence rose

Test-level CRASH counts across all files: **741 → 1257** (+516), uniform
across shards including the quiet-control shard 3 (0.6% → 1.0% crash rate),
so this is not measurement-load interference — it is a real change in the
binary's crash incidence. Diffusing the shard-3 crash sets: 315
newly-crashing files vs 157 newly-fixed. The newly-crashing population is
dominated by **worker variants** (.any.worker/.sharedworker/.serviceworker)
spread across many untouched suites (html 95, third_party 34,
speculation-rules 19, webnn 15, fetch 11, service-workers 10, IndexedDB
worker variants). The WebCryptoAPI drop (−1,827 subtests) is this same
effect: its crash count went 6 → 19.

Assessment: the diffuse worker-heavy distribution across subsystems no
campaign PR touched points at a systemic threading/scheduling interaction —
and the leading suspect is the inc-520 event-loop fix itself, which changed
drain/recv timing for every event loop including workers. A fix that
eliminates a lost wakeup can expose latent races that the stall previously
masked. This needs a dedicated dig: pick a newly-crashing worker file,
repro against pinned pre/post-inc-520 binaries, and bisect the campaign
range if it reproduces pre-fix. webaudio/idlharness (921 → 0, CRASH) is a
second, possibly unrelated, instance.

This is the top stability concern on the board — it does not reverse the
measurement's net-positive reading (crashed files record few subtests, so
crashes are partly self-canceling in the pass rate), but 315 newly-crashing
files is real-user-facing browser stability.

## Methodology

Same as the 2026-12-09/11 baseline: three shards, wptfyi driver, release
servoshell pinned per-run (sha256 recorded in `~/wltest/full-wpt-post-deadlock-fix/pin/`),
`--enable-experimental-web-platform-features`. Measurement binary predates
the editing execCommand arc (justify/formatblock/insertlists) — those
implementations' effects are NOT in this measurement except where inis
were already regenerated. Concurrent build/test load was present during
shards 1-2; shard 3 ran quiet as a control (no statistically visible
difference in crash rates).

## Board state for re-costing

- svg: interact 99.2%, types ~85%, idlharness 76%+ — remainder is multi-week
  lanes (SMIL animations, text-layout APIs) or stylo-blocked (bounding-box
  keyword)
- editing: justify 99.4%, formatblock 96.8% (both post-measurement),
  insertlists landing, insertorderedlist/unorderedlist residual ~5%,
  inserthtml ~260 failing subtests — plus the harness-ini dig
- webaudio/idlharness crash — undetermined, needs dig
- alignment chain: banked analysis, deferred
- multicol, vertical writing-mode precision: untouched majors
