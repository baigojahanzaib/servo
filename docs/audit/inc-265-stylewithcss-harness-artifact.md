# inc-265: styleWithCSS insertText expectation is a harness artifact

## Status

Refuted as an engine defect; no engine patch.

## Evidence

The remaining real-WPT `insertText` failure is:

```text
[["stylewithcss","true"],["inserttext","a"]]
"<p>[foo<span style=color:#aBcDeF>bar]</span>baz"
queryCommandState("stylewithcss") before
expected false but got true
```

This is order-dependent generated-harness state, not an editing-engine failure:

1. Every generated editing runner, including `editing/run/inserttext.html`, explicitly executes `document.execCommand("styleWithCSS", false, "true")` before running any browser tests. The comment says this is a hack to match generated expectations.
2. The failing test is the first `insertText` data case that contains an explicit `stylewithcss` command. No earlier `insertText` command sequence resets the document-wide CSS styling flag to false.
3. Therefore a conforming implementation must report state `true` before that first command. The immediately following `stylewithcss=false` case expects prior state `true`, confirming the intended chain: each case consumes the document state left by the previous case.
4. Only the first case expects prior state `false`; that expectation contradicts the runner's own initialization. Servo's result is therefore correct and the metadata expectation should remain rather than forcing a self-inconsistent engine behavior.

## Validation

inc-264 exact-commit real-WPT `insertText` validation had this as the only remaining failure in `?1001-2000` (999/1000 passing), with `?1-1000` and `?2001-last` fully passing. No further code change is justified for this assertion.
