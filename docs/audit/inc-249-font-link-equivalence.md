# Increment 249: Font/link formatting restoration equivalence

## Result

Fixed two measured `insertText` failures where replacement text inside a link gains a redundant nested `<font>` when the original formatting structure already has an equivalent outer `<font>`:

```html
foo<font color=blue><a href=http://www.google.com>[bar]</a></font>baz
foo<font color=brown><a href=http://www.google.com>[bar]</a></font>baz
```

Expected shapes preserve the original outer font and link without duplicating the font inside the link.

## Mechanism

`restore_states_and_values` implements the editing specification's string-override restoration rule. The specification only reapplies a command when the current command value is **not equivalent** to the recorded override. Servo compared strings for exact inequality instead.

Two comparisons contributed to the defect:

1. `restore_states_and_values` compared command strings by exact inequality even though the specification requires equivalent-value comparison.
2. Override recording deliberately ignores anchor-only user-agent link color, but the restoration comparison used `current_value`, which includes that link color. Thus the recorded outer-font color never matched the insertion context inside the anchor.

The implementation now uses `CommandName::are_equivalent_values` and shares a `non_anchor_forecolor_value` helper between recording and restoration. When replacement text is inside an anchor, foreground restoration compares against author-specified non-anchor formatting provenance instead of UA link presentation. Chrome produces the same expected outer-font shapes as WPT, so this is browser parity as well as WPT conformance.

## Validation

Environment: Xvfb display `:99`; WPT server on port 9422; release Feather binary.

- Feather `cargo check`: pass, 12.83s
- Feather release build: pass
- Manual font/link matrix:
  - outer blue font: `foo<font color="blue"><a ...>a</a></font>baz`
  - inner blue font: `foo<a ...><font color="blue">a</font></a>baz`
  - outer brown font: `foo<font color="brown"><a ...>a</a></font>baz`
  - outer underline: `foo<u><a ...>a</a></u>baz`
- Real WPT probe `editing/run/inserttext.html?1001-2000`:
  - before: 996 PASS / 4 FAIL
  - after: 998 PASS / 2 FAIL
  - compare-innerHTML failures drop from three to one; only the separate `a@b<b>[]c</b>` whitespace failure remains
  - exact fixed assertions: outer `font color=blue` and `font color=brown` link replacement cases
  - pass-to-fail regressions: none

The exact two now-passing expected-FAIL metadata entries were removed.
