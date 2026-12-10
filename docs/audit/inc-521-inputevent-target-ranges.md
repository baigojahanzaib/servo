# inc-521 — InputEvent target ranges, initial live-range mechanism

Status: candidate source implementation, native compilation and WPT validation pending. Dots owns inc-520–539. Engine source base: 93dd10473baadf766f6c70b0e18aab8012b13870. Native baseline artifacts in docs/audit/inc-520/; run_info revision 71d19f542480893effe6ddb28a698e88d2afefcb, binary provenance recorded by Linux lane.

## Baseline (raw JSON assertion statuses, not INI counts)

| Suite | Test results | PASS subtests | FAIL subtests | Other |
|---|---:|---:|---:|---:|
| selection | 235 | 34,137 | 376 | 6 |
| input-events | 35 | 1,309 | 1,998 | 1 |
| svg | 1,615 | 5,741 | 8,472 | 126 |

These include partial harness results; OK at test level means completed harness, not all subtests passed. Editing proper is still pending rerun. Input-events reports 1,874 FAIL assertions in test IDs containing get-target-ranges, of which 1,480 messages explicitly contain getTargetRanges and got "undefined". Two further constructor exception messages mention getTargetRanges, but are not missing-range comparisons. The broader 1,482 text match is not a conversion target.

The selected non-collapsed test variants (Backspace, Delete, TypingA) each report 31 PASS / 39 FAIL, including 35 missing-range failures and four independent innerHTML failures. Constructor range-exceptions reports 0 PASS / 4 FAIL. Shadow DOM target range file reports three failures (two automation element-not-interactable errors, one synthetic range assertion). These are measured candidate surfaces, not predicted conversions.

## Mechanism

The InputEvent getter returned an empty vector unconditionally. Add traced internal live Range storage; convert constructor-supplied StaticRange boundaries through existing checked Range setters; return StaticRange snapshots. Filter ranges to the listener's own tree during dispatch (including Window listeners), clear ranges when dispatch completes, and honor the constructor composed flag. In the existing command-driven beforeinput path, capture an independent copy of the current selection when it describes the proposed edit. Do not pretend a collapsed selection is the deletion extent. Leave plain text control events empty.

Existing command dispatch and mutation algorithms are not changed. Clipboard-specific events, collapsed deletion extents, canonical boundary normalization, cross-shadow selection editing and trusted WebDriver failures remain separate work. No per-test branches or WPT expectation edits. Review generated binding signatures, live range GC ownership, synthetic invalid offset propagation and closed-shadow retargeting on the native builder.

## Validation required before ready/merge

- Build pinned baseline and candidate with the same native release configuration. Run the original four-directory capture on affected input-events/, editing/, selection/ (full editing run outstanding).
- Run targeted original input-events tests for non-collapsed selections, range-exceptions, shadow DOM, and get-target-ranges; also run the fork-only new regression fixture tests/wpt/mozilla/tests/input-events/inputevent-target-ranges.html.
- Preserve exact identities, raw logs, hashes, environment, report coverage and actual status deltas. Use wpt-compare.py for regressions after verifying revision handling: actual run_info.revision is the engine commit, so different engine commits will currently trigger an incompatibility error. An explicit engine revision / same WPT tree provenance check is needed before cross-commit comparison; do not remove that field ad hoc or claim the gate passed.
- Verify no leaks across closed or nested shadow roots, no post-dispatch ranges, no mutation after cancellation, and no changes to text control behavior. Include separate tests for trusted and synthetic events. Do not claim all 1,480 missing-range assertions addressed: most involve collapsed deletion extent or normalization.
- Before/after: baseline as above; candidate unmeasured. No native Rust compilation, WPT execution, or conversions claimed by Dots here.
