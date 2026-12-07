# Native compatibility acceptance and prioritization (2026-12-07)

## Evidence policy

Keep the Dec 6 aggregate at 62ae22c7a4b24482454532a74172f1739f00382f intact: 1,716,224/1,865,276 subtests, 91,759/127,443 strict files. It mixes OS shards; it is not three separate full OS runs. PR #1037's 6,664 feature-on anchor parser checks are not native WPT gains. Existing PRs #1031–1044 require native validation. New tests do not retroactively increase the historical score. Do not compare different preference profiles as a shipped product gain.

## Native acceptance queue

| Priority | Area | Evidence / gate |
|---|---|---|
| P0 | Crash/timeout and heavy sites | Preserve process logs, minidumps or sanitizer reports, build ID and reproduction steps. Repeat same test IDs in isolated process and in 12-process run; rerun common failing IDs across OSes. Confirm heavy sites (GitHub etc.), tab churn, navigation, scroll, video and close/reopen in visible Feather. |
| P0 | Anchor preferences | Run #1037's matched two-file pair with identical release binary and per-process pref off/on. Preserve raw reports. Then css/css-anchor-position including negative parsing, fallback/try options, writing modes, scrolling, resizing, computed/used values and screenshot reftests. Feature-on parsing alone cannot justify changing product defaults. |
| P1 | Editing/Input Events | Native baseline/patch on #1032/#1033/#1040/#1042/#1044. Test input-events/input-events-exec-command.html, editing/other/selectall-in-editinghost.html, editing/other/selectall-without-focus.html, plus new tests from PRs. Test contenteditable, textarea, selections, clipboard, undo/redo, IME, emoji/UTF-16 and whitespace matrix. Verify cancelable beforeinput, no mutation on cancellation, input exactly once, actual selection and DOM. |
| P1 | SVG | #1031/#1038/#1041/#1045/#1046; run SVG DOM APIs and reftests, then full svg. Test nested/root SVG, transform, clipped/painted shapes, pointer-events, SVG use, viewBox, CSS/DOM mutations and live resizing. ElementFromPoint and actual trusted pointer clicks must resolve the correct painted child; visual rendering alone is insufficient. Existing raster-based architecture lacks complete geometry-aware targeting. |
| P1 | WebDriver | Run wdspec separately with raw logs; distinguish handshake, transport, protocol, action and browser behavior. Reproduce the same cases with single runner and normal runner. Never classify missing reports as passes. |
| P2 | Pointer events | #1034–1036; run pointerevent_fractional_coordinates_untrusted.html and pointerevent_tiltX_tiltY_to_azimuth_altitude.html (paths under pointerevents); verify trusted mouse/touch/pen, pointer capture/release, target transitions and device scale factor. Preserve added/missing conditional subtest identities. |
| P2 | DOM parsing and sanitizer | #1039 XMLSerializer regression and HTML serialization control; run domparsing and sanitizer-api. Include namespaces, malformed documents, adopted nodes, shadow root boundaries and sanitizer security regressions. |
| P2 | MathML/service workers | Run mathml_core_enabled and dom_serviceworker_enabled off/on independently. Exercise MathML IDL/event handlers, #1043 displaystyle inheritance/mutation, operator layout/reftests; service-worker registration, install/activate, controller, fetch, scope, update and unregister over secure origins. |
| P2 | CSS layout | Audit shapes, motion, gaps, masking, grid, typed OM, scroll animations by feature exposure, parse/computed style, layout and paint. Prioritize stable high-volume clusters only after profile check. #1029 scrollbar-gutter needs actual reserved geometry, RTL/overlay/scrollbar controls. |
| P3 | Platform APIs | WebCodecs, WebRTC, WebNN: audit WebIDL, feature flags, runtime/backend dependencies and conformance. Do not force-enable unfinished APIs to inflate a score. |

## Run protocol

1. Pin baseline commit, PR head, WPT tree/manifest, OS, hardware, build configuration, binary SHA-256, WPT runner flags and product preferences. Use two clean worktrees. Copy added regression tests into the baseline without copying the implementation change. Record if new tests cannot run in the older tree. Build release servoshell on a configured builder and the actual Feather product for visible acceptance.
2. For focused engine tests use upstream runner (from each respective worktree):
   `python3 tests/wpt/tests/wpt run --yes --headless --processes=1 --binary /absolute/path/to/servoshell --log-wptreport /absolute/path/to/before-or-after.json servo path/to/test.html`
   Use identical options and test list, separate raw reports, correct OS executable (servoshell.exe on Windows). Run testharness, reftest and wdspec as applicable; preserve actual/reference images. Use --processes=12 for comparable corpus rerun. Run at least three repetitions for suspected intermittent defects.
3. Compare raw reports with the companion tool (Node.js, no npm dependencies):
   `node docs/wiki/wpt/2026-12-05-fullrun/compare_native_wpt.cjs --self-test`
   `node docs/wiki/wpt/2026-12-05-fullrun/compare_native_wpt.cjs --before baseline.json --after patched.json > delta.json`
   Multiple non-overlapping reports per side are accepted. Duplicate file or subtest identities are rejected; repeat runs should be compared individually. Missing/added identities are reported separately. Exit 0 = strict comparison candidate (not an acceptance certificate); 2 = review required; 1 = invalid input or ambiguous duplicate. Inspect harness changes, subtest changes, missing/added cases and strict-file changes, not just net delta.
4. Manual product checks: record build ID, OS, exact URL or local fixture, expected/actual, screenshot/video, console, crashes and reproduction rate. Compare with known reference browsers where practical. Do not send production credentials to tests.
5. Merge only after full build, regression proof, reviewed raw reports, no unexpected regressions, and owner-visible checks where engine vs embedder behavior matters. Re-run current combined branch before publishing a fresh aggregate. Do not change test expectations or defaults to hide gaps.

## Comparator evidence

Eleven synthetic assertions passed in the code authoring runtime: matched transitions, harness-only changes, same-ID regression, added passing subtests, missing identities, clean improvement, subsuite identity, duplicate file and subtest rejection (tested separately), non-pass status changes, and empty-report rejection. The script compares reported data; it cannot attest to environment equivalence, corpus completeness, actual binary provenance or causation. Existing reports with duplicate subtest labels require a separate identity policy rather than silent deduplication. Native Feather acceptance not run here.
