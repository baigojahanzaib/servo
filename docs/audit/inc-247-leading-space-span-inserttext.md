# Increment 247: Leading-space span insertText canonicalization

## Result

Fixed a remaining `insertText` whitespace-canonicalization failure for:

```html
" <span> </span>[]foo"
```

Inserting a space at the caret previously produced:

```html
" <span></span>&nbsp;foo"
```

The host-leading whitespace remained while the whitespace inside the `<span>` was removed. That shape is not accepted by WPT. The accepted shapes are:

```html
" <span> </span>&nbsp;foo"
"<span></span>&nbsp;foo"
"&nbsp;foo"
```

Servo now produces:

```html
"<span></span>&nbsp;foo"
```

## Mechanism

The backward canonical-whitespace scan treated the whitespace-only text in the `<span>` as following a line break and stopped there. It therefore canonicalized only part of the contiguous collapsible-whitespace run: it removed the span text but left the preceding host-level whitespace untouched.

`Node::preceded_by_collapsible_whitespace` now detects when the first preceding non-ancestor content is another collapsible whitespace text node. In that case the backward scan may cross a line-break-following boundary and continue through invisible inline wrappers, treating the run as one whitespace sequence. Block boundaries, `<br>`, images, and visible content still stop the scan.

This intentionally follows WPT rather than Chrome's current behavior: headless Chrome also produces the rejected hybrid `" <span></span>&nbsp;foo"` shape for the same case.

## Validation

Environment: Xvfb display `:99`; WPT server on port 9422; release Feather binary.

- Feather `cargo check`: pass, 11.81s after final adjustment
- Feather release build: pass
- Manual `editing-leading-space-span.html`:
  - WPT case: `"<span></span>&nbsp;foo"`
  - plain leading whitespace: `"&nbsp;foo"`
  - whitespace after inline formatting remains `"&nbsp;x<span> </span>foo"`
- Manual inc-244 whitespace regression matrix unchanged:
  - leading insertion remains `&nbsp;abc`
  - trailing insertion cases remain `abc&nbsp;`
  - pre-line/nowrap multi-space insertion remains ` &nbsp; &nbsp;`
- Real WPT probe `editing/run/inserttext.html?1-1000`:
  - before: 999 PASS / 1 FAIL
  - after: 1000 PASS / 0 FAIL
  - exact fixed assertion: `[[["inserttext"," "]] " <span> </span>[]foo" compare innerHTML]`
  - pass-to-fail regressions: none
- Additional real WPT probe `?2001-2300`: 300 PASS / 0 FAIL

The exact leading-space/span expected-FAIL metadata entry was removed. No broad metadata normalization was performed.
