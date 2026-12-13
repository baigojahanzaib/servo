# inc-522 — WebDriver contenteditable caret initialization

Status: source implementation, native validation pending. Base ff4f8e3fdbd06f858ec8eaa95f76c09f1a182561 (feather-engine). Independent of the inc-521 target-range storage; validate combined with approved PR #1259 after its merge.

## Evidence and scope

Native round-2 PR #1261 (eccf3f776e28) preserves 957 FAIL→PASS and all four acceptance criteria. The remaining non-deletion assertion reports expected test2-5-test2-5,test2a-0-test2a-6,b-0-b-1 vs actual test2-0-test2-0,atest2-0-atest2-1,b-0-b-1. The first text insertion actually prepends, so an offset correction in the event getter would misrepresent the edit. Source trace: WebDriver Element Send Keys focuses the element and sets the newly focused input/textarea caret at the end, but the contenteditable branch is explicitly TODO. The WebDriver specification (https://www.w3.org/TR/webdriver2/#element-send-keys) requires a newly focused contenteditable caret after existing child content and preservation of an already focused caret. The existing wdspec content_editable.py has two append cases and one focused-preservation case.

Implement the missing branch in the real WebDriver handler. Resolve the caret after existing children, descending to a trailing text node when safe; do not descend into a noneditable subtree, another editing host, or a non-text leaf. Keep focus-state checks and existing text-control code. No change to the normal browser focus algorithm or to target-range reporting. The second assertion's element-child offsets involve keyboard Select All and are handled separately (inc-523). No conversion prediction from the aggregate 957 gains.

## Validation gate

- Native release build, original wdspec classic/element_send_keys/content_editable.py and related send_keys/form_controls/interactability checks. Record actual baseline/candidate statuses.
- Fork fixture tests/wpt/mozilla/tests/input-events/webdriver-contenteditable-caret.html (5 independent cases, including UTF-16 and existing selection preservation).
- On combined inc-521 + inc-522 + inc-523, run original input-events-get-target-ranges.html, full input-events and selection/editing controls. Compare identities with matched WPT tree and run environment; preserve raw reports and classify missing/crash outcomes separately. No new regressions.
- Do not claim the original non-deletion assertion fully converted until measured. No native compilation/WPT results yet for this source patch, no upstream WPT or expectation edits.
