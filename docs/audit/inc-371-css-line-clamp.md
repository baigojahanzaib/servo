# inc-371: CSS line-clamp audit

## Status

Verified working in the exact simple case on Linux.

## Evidence

Fixture: two identical width-constrained text blocks at `line-height: 10px`;
one has `display: -webkit-box; -webkit-box-orient: vertical;
-webkit-line-clamp: 2; overflow: hidden`.

```json
{"id":"c","height":20,"clientHeight":20,"scrollHeight":24,"display":"block","clamp":"2"}
{"id":"plain","height":100,"clientHeight":100,"scrollHeight":104,"display":"block","clamp":"none"}
```

The clamped block is exactly two lines tall while the unclamped control is ten
lines tall. This validates parsing, propagation, and layout clipping for the
standard legacy `-webkit-line-clamp` form.

## Remaining scope

This probe does not cover fragmentation, nested interaction, percentage
line-height edge cases, or CSS `line-clamp` shorthand without the legacy
`-webkit-box` pair.
