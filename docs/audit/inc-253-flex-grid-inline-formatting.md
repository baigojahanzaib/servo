# Increment 253: Keep inline formatting inside flex and grid items

## Result

Fixed four measured `insertText` replacement failures where formatting restored across a flex/grid item is wrapped outside the item:

```html
<div style="display:flex"><b><span>gh</span></b></div>
```

instead of the WPT-required:

```html
<div style="display:flex"><span><b>gh</b></span></div>
```

## Mechanism

Flex and grid items are blockified even when their DOM element is a `span`. Deletion therefore treats the surviving item as a block container, and formatting restoration must apply inside that container. The force-value algorithm previously used only HTML allowed-child semantics: a DOM `span` is an allowed child of `span`, even when CSS blockifies it. That caused bold restoration to wrap the flex/grid item itself.

The implementation now treats only layout-inline allowed children as inline formattable nodes. CSS-blockified containers recurse into their inline contents instead, so the restored `<b>` is created around the replacement text inside the item.

## Validation

- Feather `cargo check`: passed in 17.11s.
- Feather release build: passed.
- Manual staged flex probe after fix:
  - deletion-only state: `"<div style=\"display:flex\"><span id=\"s1\"></span></div>"`, selection `span1:0`
  - after inserting `g`: `"<div style=\"display:flex\"><span id=\"s1\"><b>g</b></span></div>"`
- Real WPT `inserttext-probe.html`:
  - `?1-1000`: 1000/1000 passing.
  - `?1001-2000`: 998/1000 passing; only the pre-existing autolink-boundary whitespace compare failure and the pre-existing styleWithCSS state failure.
  - `?2001-last`: 1009/1009 passing, including all four flex/grid target assertions. Zero regressions or panics.
- Removed the four exact flex/grid expected-FAIL metadata entries; the entire `?2001-last` metadata section is now empty and was removed.
- Real WPT `bold-probe.html` regression validation:
  - `?1-1000`: 987/1000 passing.
  - `?1001-2000`: 996/1000 passing.
  - `?2001-3000`: 979/1000 passing.
  - `?3001-last`: 53/64 passing.
  - Every failure in all four ranges matched existing metadata; zero unexpected failures.
