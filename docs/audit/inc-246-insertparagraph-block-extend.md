# inc-246: block-extended insertParagraph node discovery

## Defect

Newline `insertText` in a bare editing host inserted an empty paragraph at the
caret instead of wrapping and splitting the existing line:

```text
foo[]bar + defaultparagraphseparator=div + "\n"
expected: <div>foo</div><div>bar</div>
actual:   foo<div><br></div>bar
```

The same defect affected `p` separators and multi-character insertions
containing a newline.

## Mechanism

`insertParagraph` block-extends the collapsed range and then must find the
first node in tree order contained in that range which is an allowed child of
`p`. Servo incorrectly examined only direct children of the range's common
ancestor. For bare editable text, block extension expands outside the editing
host, making the editing host itself the only direct contained child. Because
a `div` is not an allowed child of `p`, the node list was empty and the
fallback empty-container path ran.

The implementation now uses all contained nodes in tree order. It skips the
editing host because it is not allowed, then finds the first text/inline node
and wraps the line before splitting it.

## Validation

Feather `cargo check`: passed in 21.61s.
Release build: passed.

Manual matrix:

```text
bare-div-newline => <div>foo</div><div>bar</div>
bare-p-newline => <p>foo</p><p>bar</p>
bare-div-multi => <div>fooabc</div><div>defbar</div>
bare-p-multi => <p>fooabc</p><p>defbar</p>
existing-p => <p>foo</p><p>bar</p>
existing-div => <div>foo</div><div>bar</div>
```

Real instrumented WPT `editing/run/inserttext-probe.html?1-1000` produced
1000 results with no panic: 999 PASS / 1 FAIL. The prior captured baseline
was 995 PASS / 5 FAIL, so the four newline/defaultparagraphseparator
subtests were fixed with zero measured pass-to-fail regressions. The only
remaining failure in this range is the already-known leading-space/span case.
The temporary instrumentation file was not committed.

Four exact stale expected-FAIL entries were removed.
