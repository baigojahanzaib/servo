# Native acceptance: nested SVG serialization invalidation

The outer SVG raster is derived from the full descendant tree. Previously the common mutation helper and the late use-resolution path stopped at the nearest SVG root. The patch marks all same-tree SVG ancestors dirty; the existing damage and reserialization pipeline remains unchanged. It does not cross shadow boundaries or fix general SVG hit testing.

## Reproduce / accept

1. Use two clean worktrees: current feather-engine baseline and this PR. Build each with the repository's documented release build, for example `./mach build --release` on a configured builder. Use the same WPT revision, platform, font setup and build options.
2. Copy the added test and reference unchanged into the baseline worktree to obtain a meaningful before result. From each worktree run:
   `python3 tests/wpt/tests/wpt run --yes --headless --processes=1 --binary /absolute/path/to/servoshell --log-wptreport /absolute/path/to/unique-report.json servo svg/struct/reftests/feather-svg-nested-cache-mutation.html`
   Use the matching executable for the host platform. On Windows use the configured Python launcher and servoshell.exe. Record the precise command.
3. The test must render solid green after red-to-green mutation. Save baseline and patched actual/reference screenshots if it fails. Repeat at least three times; an unexpected intermittent red/blank frame is a failure, not a pass.
4. In a visible Feather build, use the same local test served over HTTP. Exercise attribute changes, nested child insertion/removal, and late same-tree use resolution, including sibling SVGs and disconnected trees. Check the outer and inner pixels update, with no white/blank flicker. Repeat on an SVG-heavy website; compare frame times and memory with baseline.
5. Run the full svg/struct and svg/rendering suites available in the checkout, then broader svg tests, plus a smoke of editing and HTML. Keep the same test IDs and record regressions, crashes and timeouts. Do not update expectations or count gains without raw native reports.

Scope: source review and regression design only; native build and rendering not run in ChatGPT. The regression is a proposed test, not a measured WPT improvement.
