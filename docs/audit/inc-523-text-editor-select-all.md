# inc-523 — Keyboard Select All in text-only editing hosts

Status: candidate source implementation; native validation pending. Base 107327c0ab67933b59c43200c2bf6a56a2606fd3 (post-inc-521 engine tip).

Round-2 evidence in #1261: non-deletion target-range assertion expected test2-5-test2-5,test2a-0-test2a-6,b-0-b-1; actual test2-0-test2-0,atest2-0-atest2-1,b-0-b-1. The first mismatch stems from missing WebDriver newly focused caret initialization (inc-522, #1266). The second offset 1 describes the editing host's child index, not its text length: the existing keyboard Select All action directly invokes SelectAllChildren(host). The InputEvent getter is correctly reflecting the current live selection, so it must not invent offsets.

Implement text-node boundary selection at the user-driven selection action for nonempty text-only editing hosts, including adjacent text nodes. Keep complex markup, empty selections, text controls, whole-document selection and the public DOM SelectAllChildren method unchanged. Mixed content handling is deliberately outside this bounded mechanism. No per-test paths, expectation edits or synthetic event dispatch.

Native gate:
- Build and run the four-case fork fixture keyboard-select-all-text-editor.html. Check existing keyboard-select-all.html and keyboard-select-all-no-body.html.
- Run original input-events-get-target-ranges.html on inc-521 + inc-522 + inc-523, confirm the second subtest matches all three expected ranges, the textarea remains PASS, and the separate word-deletion failure remains classified honestly.
- Run input-events, editing and selection regression controls on the same environment; verify the 957 inc-521 conversions remain. Require zero reproducible new regressions; report coverage/crash instability rather than equating missing assertions with failures or passes.
- Native results and any conversions are not yet measured for this increment.
