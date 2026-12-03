# Increment 248: insertText expected-FAIL metadata normalization

## Result

Removed 42 stale `insertText` expected-FAIL entries after validating the exact assertions against real WPT output. These were mechanical metadata corrections only; no engine behavior changed.

The normalization intentionally excluded the leading-space/span entry because that behavior change is handled by inc-247 in parallel. All entries removed here insert ordinary text (`a`, `g`/`h`) and are independent of the inc-247 whitespace-canonicalization change.

## Validation method

A temporary WPT probe logged every completed assertion with exact test names and status. Metadata names were normalized by removing WPT metadata's outer subtest brackets and unescaping `\]` / `\\` sequences before exact matching. No substring or heuristic matching was used.

Validated ranges on the current release build:

- `editing/run/inserttext.html?1-1000`: 1000 PASS / 0 FAIL
- `editing/run/inserttext.html?1001-2000`: 996 PASS / 4 FAIL
- `editing/run/inserttext.html?2001-2300`: 300 PASS / 0 FAIL
- `editing/run/inserttext.html?2301-last`: 699 PASS / 10 FAIL

The temporary probe file was deleted before commit.

## Metadata removed

- `?2001-last`: 2 stale entries; the plain block-level replacement cases now pass
- `?1001-2000`: 39 stale entries; cross-paragraph replacement, color-span replacement, and most nested inline-formatting replacement cases now pass
- `?1-1000`: 1 stale entry; plain `"foo[bar]baz"` replacement now passes

## Remaining measured failures

Thirteen distinct expected-FAIL assertions remain active:

1. Four flex/grid block-merge cases (`<div style=display:flex/grid>` with `<b>` content)
2. Two table-row replacement cases (`<td>` and `<th>`)
3. Four preformatted trailing-newline cases (`white-space:pre` / `pre-line`)
4. One inline-boundary whitespace case: `"a@b<b>[]c</b>"` produces a normal space instead of NBSP
5. Two outer-font-over-link replacement cases (`font color=blue` / `brown` outside the anchor)

These are real measured failures and were not removed.
