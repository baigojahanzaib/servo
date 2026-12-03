# Increment 252: Trim pre-line trailing spaces before insertion

## Result

Fixed the two measured `insertText` failures for:

```html
<div style=white-space:pre-line>abc []\n</div>
```

Servo inserts after the trailing space (`abc X\n` / `abc XY\n`). WPT accepts only shapes where the inserted text is at the end of the logical line before either no space or the trailing space (`abcX`, `abcX\n`, `abcX \n`, and analogously for `XY`). Chrome emits `abcX\n`.

## Mechanism

`insertText` Step 11 invoked whitespace canonicalization with `Default::default()` for `fix collapsed space`; for a Rust bool that is false, while the editing specification default is true.

Even with that corrected, the trailing-space trimming check only recognized a text node ending before a structural line break. In this case the newline is inside the same text node. Whitespace canonicalization now also treats an offset directly before a preserved newline in a `preserve-breaks` (`pre-line`) context as a line-end boundary, allowing the trailing regular space to be removed before insertion.

## Validation

- Feather `cargo check`: passed in 13.17s.
- Feather release build: passed.
- Real WPT `inserttext-probe.html` before rebasing onto the merged table-placeholder fix:
  - `?1-1000`: 1000/1000 passing, zero failures.
  - `?1001-2000`: 998/1000 passing; only the two pre-existing measured failures.
  - `?2001-last`: 1003/1009 passing. Both target pre-line compare-innerHTML assertions passed; the remaining compare failures were the four flex/grid cases plus the two table cases already fixed separately in inc-251.
- Removed the two exact pre-line expected-FAIL metadata entries.
