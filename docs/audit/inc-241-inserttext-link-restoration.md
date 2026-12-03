# inc-241 — insertText link restoration across selection boundaries

## Defect

The real editing WPT case

```text
foo<a href=http://www.google.com>[bar</a>baz]
```

produced

```html
foo<a href="http://www.google.com">a</a>
```

but the expected replacement is plain text:

```html
fooa
```

A manual Chromium comparison produced the same plain-text shape. This was not a
per-test metadata problem: several independent editing mechanisms combined to
preserve or recreate the wrong formatting.

## Root causes and fixes

1. `insertText` deletes with `strip wrappers false` so replacement text keeps
   the formatting of the replaced text. That is correct for simple inline
   formatting, but a link must not implicitly expand when the selection crosses
   out of the link. Empty inline link chains are now stripped when the deletion
   starts inside a link and ends outside it.

2. Even when deletion removed the link, restoration could execute `createLink`
   again. The insertion algorithm records value overrides and then moves the
   selection internally; those selection movements clear document overrides
   before the later restoration step inspects them. Value overrides produced by
   restoration are now distinguished from explicit formatting-command overrides
   and that provenance is carried in the recorded state. A restoration-created
   `createLink` override therefore suppresses recreation of a removed link,
   while an explicit collapsed `createLink` override can still affect later
   insertion.

3. Links are underlined by the user-agent stylesheet. That presentation was
   recorded as an explicit underline state, so removing the link could turn the
   replacement into `<u>a</u>`. Recording now treats underline as present only
   when a non-anchor ancestor contributes it; explicit `<u>` inside or outside
   the link is still preserved.

4. Font elements created for color restoration can have no `size` attribute.
   The font-size effective-value walk stopped at those elements and returned an
   empty size instead of continuing to the real font-size source, which could
   manufacture `<font size="7">`. Empty legacy font sizes are now ignored, as
   empty color and face attributes already were.

## Validation

Release build:

```text
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo build --release
Finished release profile successfully.
```

Manual cross-format matrix after the fix:

```text
bold => foo<b>a</b>
italic => foo<i>a</i>
strike => foo<s>a</s>
sub => foo<sub>a</sub>
sup => foo<sup>a</sup>
underline => foo<u>a</u>
link => fooa
fontface => foo<font face="sans-serif">a</font>
fontsize => foo<font size="4">a</font>
fontcolor => foo<font color="#0000FF">a</font>
spanbg => foo<span style="background-color:#00FFFF">a</span>
```

Explicit collapsed-link behavior remains functional rather than becoming a
no-op:

```text
after createLink at collapsed insertion point: html=foo
after insertText: html=foo<a href="http://www.google.com">x</a>
```

The real WPT harness logic was run through a temporary instrumented copy of
`editing/run/inserttext.html` with per-result logging. Range `?2300-2900`
produced 601 subtest results and no panic. Relevant measurements:

```text
foo<a href=http://www.google.com>[bar</a>baz]                  PASS
foo<a href=http://www.google.com><u>[bar</u></a>baz]           PASS
foo<u><a href=http://www.google.com>[bar</a></u>baz]           PASS
foo<b>[bar</b>baz]                                             PASS
foo<a href=http://www.google.com><font color=blue>[bar</font></a>baz]
  FAIL expected "foo<font color=\"blue\">a</font>" but got "fooa"
foo<font color=blue><a href=http://www.google.com>[bar</a></font>baz]
  FAIL expected "foo<font color=\"blue\">a</font>" but got "fooa"
```

The first two link/underline cases and the plain link case had stale
`expected: FAIL` metadata, which this change removes. The font-color link cases
remain correctly marked as failures: color restoration across a removed link is
still an open defect. The temporary WPT instrumentation file was not committed.

## Remaining limitations

* Nested font color/face restoration across a removed link is still incomplete.
* Author-level `text-decoration` on an anchor itself is not distinguished from
  the user-agent link underline; the recording heuristic treats anchor-derived
  underline as link presentation.
* Whitespace canonicalization, full-selection formatting, mixed nesting, IME,
  clipboard rich-data fidelity, undo/redo, and cross-block editing remain open
  audit areas.
