# Increment 250: Preformatted placeholder newline insertion

## Result

Fixed two measured `insertText` failures where a newline-only text node acts as the placeholder line break for an otherwise empty preformatted editable block:

```html
<div style=white-space:pre>[]\n</div>
<div style=white-space:pre-line>[]\n</div>
```

WPT and Chrome both remove that placeholder newline when typing `X`, producing only `X`. Servo previously inserted before it and produced `X\n`.

## Mechanism

Servo already classifies a newline-only text node as a collapsed line break in preformatted editing contexts. The element-insertion path consumes collapsed `<br>` placeholders, but the text-insertion path did not consume the equivalent newline-text placeholder. When insertion is at offset zero of such a collapsed newline text node, the newline is now consumed as part of insertion.

The separate `abc []\n` pre-line failures are not expected to be fixed by this increment; they involve whitespace canonicalization before a non-empty preformatted line.

## Validation

Environment: Xvfb display `:99`; WPT server on port 9422; release Feather binary.

- Feather `cargo check`: pass, 13.21s
- Feather release build: pass
- Manual preformatted-placeholder matrix:
  - empty pre: `<div style="white-space:pre">X</div>`
  - empty pre-line: `<div style="white-space:pre-line">X</div>`
  - nonempty pre control unchanged: `abcX\n`
  - separate `abc \n` pre-line whitespace case unchanged and still open
- Real WPT probe `editing/run/inserttext.html?2001-last`:
  - before: 999 PASS / 10 FAIL
  - after: 1001 PASS / 8 FAIL
  - exact fixed assertions: `<div style=white-space:pre>[]\n</div>` and `<div style=white-space:pre-line>[]\n</div>`
  - pass-to-fail regressions: none

The exact two now-passing expected-FAIL metadata entries were removed. The two `abc []\n` pre-line entries remain measured failures.
