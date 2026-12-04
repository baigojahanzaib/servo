# inc-333: whitespace after non-editable islands

## Measured defect

```text
<span contenteditable="false">A</span><br>[]&nbsp;; ...
```

Backward deletion removes the intervening `<br>`. WPT expects the exposed leading whitespace before `;` to remain non-breaking; Servo serialized it as an ordinary space.

## Mechanism hypothesis

The initial caret canonicalization preserves the NBSP because it follows a line break. During deletion of the break, `delete_the_selection` canonicalizes again after the break is gone. At that point the whitespace no longer follows a line break, so a length-one canonical whitespace sequence becomes an ordinary space.

The canonicalization scan cannot descend into the non-editable island, so it starts at the editable boundary immediately after that atomic island. That position is effectively the start of the editable whitespace run, so its first whitespace character needs the same non-breaking treatment as line-start whitespace.

## Fix

Treat a canonicalization range whose start position immediately follows a non-editable inline node as non-breaking-start whitespace when constructing the replacement sequence.

## Validation

Exact release validation at the final commit:

- delete: 7835→7836 passing assertions; exactly the target fixed; zero regressions
- forwarddelete: unchanged at 7483 passing assertions; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions
