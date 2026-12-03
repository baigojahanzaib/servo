# inc-245: image-first insertText formatting provenance

## Defect

Four nested-inline `insertText` WPT cases whose first selected formattable node
was an image produced output indistinguishable from the original formatted
text. For example, replacing `<img>de` inside `<b><i>` inserted replacement
text as formatted `def` instead of unformatted text before the remaining
formatted `f`.

## Mechanism

Styled text at the start of a deletion is intentionally used as formatting
provenance for replacement text. Images are different: they are replaced
elements, so their inline formatting is not formatting of surrounding text.
The WPT data explicitly requires that inline styles not be preserved when the
first selected content is an `<img>` and it is replaced.

Deletion now detects that case. It normalizes the insertion start back out of
inline wrappers instead of forward into them, and does not record formatting
state/value overrides from the image itself. Styled-text-first selections still
use the existing formatting-preserving path.

## Validation

Feather `cargo check`: passed in 13.25s.
Release build: passed.

Manual matrix on the exact three boundary shapes matched Chromium and WPT:

```text
partial => <div>abcde<b><i>f</i></b>ghi</div>
inside-end => <div>abcdefghi</div>
after-wrapper => <div>abcdefghi</div>
```

Real instrumented WPT `editing/run/inserttext-probe.html?2300-2900` produced
601 results with no panic: 601 PASS / 0 FAIL. The four image compare-innerHTML
subtests all passed. The pre-fix baseline for the same range was 597 PASS /
4 FAIL, so this fixed four subtests with zero measured pass-to-fail
regressions. The temporary instrumentation file was not committed.

Four exact stale expected-FAIL entries were removed.
