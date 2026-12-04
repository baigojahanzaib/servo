# Increment 357: webview evaluation lifetime

## Finding

The apparent input-mutation box-tree stall banked in inc-356 was a test lifetime artifact, not a layout deadlock.

`evaluate_javascript` takes its `WebView` argument by value. Many accessibility tests passed the only test-owned handle directly when mutating the document, then waited for accessibility updates. When JavaScript evaluation completed, the helper dropped that handle and started closing the webview while the test was still spinning for the mutation update. Close processing then raced the mutation reflow, which made shutdown-time layout progress look like evidence of a box-tree deadlock.

## Correction

Accessibility tests now keep ownership by passing `webview.clone()` to `evaluate_javascript`. The helper may still consume the clone, while the original webview remains alive for the subsequent accessibility-update wait.

This supersedes the causal conclusion in inc-356. Layout instrumentation did establish that accessibility damage mapping and update delivery work once layout completes: mutation damage mapped to existing accessibility nodes, produced a two-node `TreeUpdate`, and sent it successfully. The missing update was caused by the closing webview/test harness race, not by damage propagation or accessibility serialization.

## Validation

On the Linux development VM, all four previously hang-prone input tests passed individually in about 0.2 seconds each:

- `test_accessibility_dynamic_input_text_updates`
- `test_accessibility_empty_input_caret`
- `test_accessibility_text_input_selection`
- `test_accessibility_numeric_and_nontext_input_values`

No native macOS validation is claimed.
