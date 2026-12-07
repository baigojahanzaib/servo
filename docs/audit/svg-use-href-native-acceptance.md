# Native acceptance: SVG use href precedence

SVG 2 gives the unnamespaced href attribute precedence over xlink:href whenever href is present. Both the DOM instance resolver and serialization fallback used empty-string checks instead of presence checks. This patch changes only attribute selection. It does not fix stale existing shadow instances, external references, cycle detection, tree-scope rasterization or full SVG hit testing.

## Reproduce / accept

1. Build baseline and PR in clean worktrees using the same release configuration and pinned WPT tree. Copy the new test and reference into the baseline as well.
2. Run each binary against the same test:
   `python3 tests/wpt/tests/wpt run --yes --headless --processes=1 --binary /absolute/path/to/servoshell --log-wptreport /absolute/path/to/unique-report.json servo svg/struct/reftests/feather-svg-use-href-precedence.svg`
   Use the platform-specific executable and Python launcher. Repeat and capture actual/reference images.
3. Expected: first and third 50x50 cells green; center cell white. This covers conflicting modern/legacy href, explicitly empty modern href, and legacy-only fallback.
4. The same-root and cross-root standalone SVG reftests cover conflicting modern/legacy href, explicitly empty modern href, and legacy-only fallback. Inline HTML `<use>` rasterization has a separate pre-existing blank-rendering defect, so these tests intentionally exercise the SVG document instance path rather than adding a permanently failing inline HTML reftest. Mutate href from valid to empty to absent, then retarget it, and compare to another browser. Record any stale shadow-instance behavior separately, including click targets; do not claim that this patch fixes it.
5. Run existing SVG use and linking reftests and SVG DOM tests. Check that old sprite sheets still render, no extra clones appear, and invalid or empty references do not crash. Do not edit expectations or bank an improvement before native results.

Linux validation: both standalone SVG reftests pass in a release servoshell build. Inline HTML `<use>` rendering remains a separate pre-existing defect and is not claimed as fixed.
