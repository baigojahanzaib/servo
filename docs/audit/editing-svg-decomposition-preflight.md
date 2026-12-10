# Editing and native SVG: decomposition preflight

Date: 2026-12-10. Source snapshot: 8d776445f90f85004447cc9b7d0773e6e299de1b (feather-engine).
Status: static source/metadata inventory; native WPT baseline still required. Audit increment allocation pending coordination; the existing shared series already has collisions (inc-215).

## Evidence and measurement boundaries

GitHub recursive trees for the individual metadata subdirectories were complete (truncated=false). Counted only tracked .ini blobs, not assertions, test files, or failures. An expectation file can record skips, crashes, timeouts, conditional expectations or multiple subtests; its presence is not proof of a current failure. Do not combine these numbers with the historical failing-subtest count.

| Suite | Tracked .ini files | Breakdown |
|---|---:|---|
| editing | 154 | run 42; other 69; edit-context 16; whitespaces 15; plaintext-only 8; crashtests 3; root 1 |
| selection | 53 | root 35; contenteditable 7; caret 3; bidi 3; shadow-dom 2; crashtests 2; textcontrols 1 |
| input-events | 21 | root 21 |
| svg | 1,206 | animations 324; painting 149; types 102; text 82; geometry 78; linking 75; path 68; styling 63; struct 57; interact 44; pservers 33; coordinate-systems 32; embedded 27; shapes 22; extensibility 19; render 10; scripted 10; fonts 4; layout 3; root 2; as-image 1; top-level-document 1 |

Reproduce the static counts in a clean checkout:

    git ls-tree -r --name-only 8d776445f90f85004447cc9b7d0773e6e299de1b -- tests/wpt/meta/svg tests/wpt/meta/editing tests/wpt/meta/selection tests/wpt/meta/input-events | python3 -c 'import sys,collections; c=collections.Counter(); [c.update([(p[3],p[4] if len(p)>5 else "(root)")]) for s in sys.stdin if (p:=s.strip().split("/"))[-1].endswith(".ini")]; print(*sorted(c.items()),sep="\n")'

Historical inc-503 reports 15,313 editing and 8,640 SVG failing subtests; these are prior audit values, not new measurements or combined-suite counts. The SVG metadata count above is also not comparable to inc-503's test-file inventory.

## Editing lane

Existing architecture:
- components/script/dom/document/editing.rs implements beforeinput dispatch, queued input dispatch, cut/paste hooks and editing keyboard handling. Its TODOs identify composition and motion handling as separate work.
- components/script/dom/selection.rs implements anchors/focus, direction, add/remove ranges, collapse/extend, composed ranges, setBaseAndExtent, deleteFromDocument and other Selection operations. Selection.webidl does not expose modify.
- InputEvent.webidl already exposes data, inputType, isComposing, dataTransfer and getTargetRanges. Exposure alone does not prove correct dispatch.
- inc-238 through inc-338 contain extensive editing work. In particular inc-338 records all measured compare-innerHTML assertions passing in delete, forwarddelete and insertText matrices, with generated styleWithCSS harness artifacts remaining. Do not restart these mechanisms blindly.
- inc-362 through inc-389 record further contenteditable selection, caret, geometry and layout work.

Dependency order (proposed, not a quantified conversion promise):
1. Run editing/, selection/ and input-events/ on a pinned release build and WPT revision; preserve raw reports. Group failing testharness assertions by command/API, reftest results separately, and separate top-level harness errors, skips, crashes and timeouts.
2. Reproduce highest-count remaining execCommand groups with actual DOM input/output and command state/value controls. Check formatting, block/list transformations, undo/redo and plaintext-only before selecting a mechanism. Avoid rewriting already-verified insertion/deletion cases.
3. Verify selection boundary and direction invariants, composed ranges, selectionchange scheduling and non-editable islands; isolate selection.modify as a distinct movement/geometry dependency.
4. Build cancelable beforeinput/input parity with real target ranges, event ordering, keyboard/clipboard actions and non-mutation after cancellation. Distinguish script-only and trusted-input tests; do not treat an unimplemented automation action as evidence of engine semantics.
5. Coordinate caret/IME and platform text-input plumbing where real trusted events or layout queries are needed.

## SVG lane

Correction to the original premise: SVG is not DOM-absent. components/script/dom/svg has 29 Rust source files (including mod.rs). SVGSVGElement provides createSVGPoint, createSVGMatrix, createSVGRect and getElementById. SVGElement provides style, dataset and ownerSVGElement among other interfaces; SVGUseElement and SVGScriptElement also exist. Standalone SVG use-href reftests have prior native passes recorded in svg-use-href-native-acceptance.md. This does not establish full inline/document SVG conformance.

Concrete missing interfaces at the snapshot:
- SVGGraphicsElement.webidl comments out transform, getBBox, getCTM, getScreenCTM and SVGBoundingBoxOptions. The Rust graphics class presently supplies inheritance, not these methods.
- SVGGeometryElement.webidl comments out pathLength, isPointInFill, isPointInStroke, getTotalLength and getPointAtLength.
- SVGSVGElement.webidl comments out animated viewport lengths, currentScale/currentTranslate, intersection/enclosure queries and several legacy factories.
- components/layout/replaced.rs uses SVGElementData and ReplacedContentKind::SVGElement with SVG-specific intrinsic sizing. inc-503 describes whole-tree resvg rasterization in this path. Existing SVGElement invalidation machinery already marks serialization cache damage; avoid duplicating it.

The 324 animation metadata files and 102 types files are a signal for further classification, not necessarily implementable conversions. Geometry/path/coordinate systems have 178 metadata files collectively; these overlap with rendering and API behaviors at mechanism level. Painting, styling, text, linking and struct cannot be classified as image-only or native-only based on directory names. A report-level classification is still required.

Proposed native SVG architecture sequence:
A. Baseline and audit overlap: split image-only vs inline vs standalone document vs object/iframe; split DOM interface exposure from behavioral assertions, rendering reftests and trusted input. Check open PRs #1087, #1089 and #1093 before changing use-target validity, imported sprite invalidation or computed style serialization.
B. Establish a shared local geometry/viewport/transform representation for supported basic shapes and paths. Prove coordinate transforms, units, nested viewports and invalidation. Use the same representation for geometry queries and later rendering; don't implement getBBox as the outer raster-box bounds or getCTM as a constant.
C. Expose and test SVGGraphicsElement geometry APIs on the supported subset. Distinguish local bounds, viewport transforms and screen transforms. Then geometry/path metrics and animated values, with actual semantics rather than interface-only stubs.
D. Introduce an incremental vector fragment/painting path for a bounded subset (root viewport, groups, rect/circle/ellipse/line and paths); preserve existing rasterized image behavior and avoid double-painting. Ensure nested clips, paint order, CSS style, transform and damage propagation. Keep unsupported features on a tested compatibility route; do not silently degrade working pages.
E. Add DOM-linked hit testing, pointer-events, event targets and SVG use-instance retargeting; integrate shared geometry with text, foreignObject, resources, clipping/masking and gradients as dependencies permit.
F. Implement animated state/timing and invalidation on shared geometry and style, then document/container integration gaps and full regression coverage.

This is a proposed architecture, not a claim of an existing native SVG pipeline. A builder must confirm the concrete layout/paint interfaces, performance and memory implications before landing code. Preserve existing image and standalone SVG behavior throughout.

## Native baseline and PR acceptance

On the same configured native builder, use separate clean baseline and candidate worktrees, pinned WPT revision, matching release build options, platform/fonts, preferences and process count. Build with the repository's documented mach release build command; run the real harness (./mach test-wpt editing/ selection/ input-events/ svg/, selecting the affected suites for each incremental PR). Use the harness help/configuration for report output and record the actual commands and versions. Archive raw WPT reports with commit identifiers, per-test IDs/subtest names and unexpected results; repeat unstable results. For SVG, collect actual/reference screenshots on reftest failures and verify an inline-SVG-heavy page, a standalone SVG and image embedding. For editing, use a representative local contenteditable fixture with actual key, selection and clipboard interactions.

For each mechanism report baseline/candidate totals, newly passing and regressed subtests on the same test identities, crashes/timeouts/skips, reftest changes, and negative findings. Do not count expectation edits as a pass or report a new conformance percentage without a native denominator. No engine code or WPT metadata was modified in this preflight. No native build or WPT execution was performed here; the conversion count is unmeasured. The next gate is native baseline plus coordinated increment allocation.

## WPT comparison utility — implemented on this draft

`etc/wpt-compare.py` reads the existing harness's `--log-wptreport` JSON output (including disjoint shards) and compares raw statuses by exact test URL and subtest name. It ignores expected-status metadata, separates top-level outcomes from comparable completed testharness subtests, and reports lost coverage, changed statuses, newly abnormal outcomes, and regressions. It deliberately does not treat a recovered timeout as an assertion conversion. Report file hashes, caller-supplied commit identifiers and run-info are retained. Duplicate identities and incompatible run-info fail closed.

Example (on the configured builder, after separate pinned baseline/candidate builds and harness runs with `--log-wptreport`):

    python3 etc/wpt-compare.py --baseline baseline.json --candidate candidate.json --baseline-commit BASE_SHA --candidate-commit CANDIDATE_SHA > delta.json

Exit 0 indicates the comparison gate passed, 1 flags coverage loss/mismatch, regression or newly abnormal results, and 2 indicates invalid inputs. The gate is conservative: harness recovery or differing subtest identities need separate human review. Identical failures can pass the comparison gate; this is not a claim of full conformance or sufficient proof of report completeness. Confirm the intended test inventory, pinned revision, actual commands/build identities and repeats separately. The utility does not distinguish test types from top-level statuses alone.

Local verification: `python3 etc/wpt-compare.py --self-test` passed 10 synthetic tests; `python3 -m py_compile etc/wpt-compare.py` passed. The pushed blob matches the locally tested blob (5f3e67013e5b0398bd64d4703ccf4c1fffa2d1e5). No actual native WPT reports were available in this workspace. No engine rendering/editing code or WPT expectations changed in this increment.
