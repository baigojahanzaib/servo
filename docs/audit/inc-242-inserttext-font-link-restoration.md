# inc-242 — insertText font restoration across removed links

## Defect

After inc-241, the remaining cross-boundary WPT failures included:

```text
foo<a href=http://www.google.com><font color=blue>[bar</font></a>baz]
foo<font color=blue><a href=http://www.google.com>[bar</a></font>baz]
```

The replacement lost the non-link font color entirely. A first implementation
attempt also showed that fixing color execution alone caused two further
mechanism defects:

* link text was preserved as an explicit `<font color="#000023">` because the
  user-agent link color was recorded as if it were author formatting;
* replacement font elements were recreated with canonical hexadecimal colors,
  while the reference implementation preserves the original non-link `<font>`
  wrapper and its original attribute spelling.

## Mechanism changes

1. `foreColor` now validates values as CSS colors instead of only accepting
   seven-character `#rrggbb` simple colors. Named colors such as `blue` are
   therefore executable values, while `currentColor` remains rejected as the
   specification requires.

2. Font-size loose equivalence now compares resolved pixel sizes for legacy
   font sizes/CSS size keywords and pixel values. Servo represents several
   editing command values as legacy digits, so digits are accepted in addition
   to the keywords named by the specification. This prevents a default size-3
   font from being treated as different from the surrounding `16px` text and
   manufacturing `<font size="7">` restoration.

3. When recording `foreColor` inside a link, user-agent link color is not
   treated as formatting to transfer to replacement text. If a non-anchor
   ancestor contributes color through a font `color` attribute or inline style,
   that non-link color is recorded instead.

4. Crossed-out link deletion now removes a contentless link while preserving
   its descendants instead of stripping the whole empty inline chain. Non-link
   formatting inside or outside the link therefore survives directly, including
   the original `<font color="blue">` element and attribute spelling. Links
   themselves still do not extend across replacement boundaries.

## Validation

Compile and exact-commit release validation passed:

```text
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check
Finished dev profile successfully.
LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo build --release
Finished release profile successfully in 7m39s.
```

Final manual cross-format matrices:

```text
LINKMATRIX plain => fooa
LINKMATRIX font-in-link => foo<font color="blue">a</font>
LINKMATRIX link-in-font => foo<font color="blue">a</font>
LINKMATRIX u-in-link => foo<u>a</u>
LINKMATRIX link-in-u => foo<u>a</u>

FORMATMATRIX bold => foo<b>a</b>
FORMATMATRIX italic => foo<i>a</i>
FORMATMATRIX strike => foo<s>a</s>
FORMATMATRIX sub => foo<sub>a</sub>
FORMATMATRIX sup => foo<sup>a</sup>
FORMATMATRIX underline => foo<u>a</u>
FORMATMATRIX link => fooa
FORMATMATRIX fontface => foo<font face="sans-serif">a</font>
FORMATMATRIX fontsize => foo<font size="4">a</font>
FORMATMATRIX fontcolor => foo<font color="#0000FF">a</font>
FORMATMATRIX spanbg => foo<span style="background-color:#00FFFF">a</span>
```

Explicit collapsed-link insertion remains functional:

```text
aftercreate html=foo qv=
final html=foo<a href="http://www.google.com">x</a> qv=
```

The real WPT harness logic was run through a temporary instrumented copy of
`editing/run/inserttext.html` with per-result logging. Range `?2300-2900`
produced 601 subtest results and no panic. Relevant final measurements:

```text
foo<a href=http://www.google.com><font color=blue>[bar</font></a>baz]      PASS
foo<font color=blue><a href=http://www.google.com>[bar</a></font>baz]      PASS
foo<a href=http://www.google.com><font color=brown>[bar</font></a>baz]     PASS
foo<font color=brown><a href=http://www.google.com>[bar</a></font>baz]     PASS
foo<a href=http://www.google.com><font color=black>[bar</font></a>baz]     PASS
foo<font size=4>[bar</font>baz]                                            PASS
foo<font color=#0000FF>[bar</font>baz]                                     PASS
foo<span style=background-color:#00FFFF>[bar</span>baz]                    PASS
foo<a href=http://www.google.com><u>[bar</u></a>baz]                       PASS
foo<u><a href=http://www.google.com>[bar</a></u>baz]                       PASS
```

A second instrumented range `?1700-2300` also produced 601 subtest results and
no panic; every one of the 38 expected-FAIL compare-innerHTML entries observed
in that range passed, including the cross-start nested font/link, underline,
font-size, font-face, font-color, background, and simple inline-format cases.

Across both ranges, 67 exact expected-FAIL metadata entries whose
compare-innerHTML subtests passed in real WPT evidence were removed. Several are unrelated stale
editing entries rather than direct font/link cases; they are metadata
corrections only. The temporary WPT instrumentation file was not committed.

## Remaining limitations

* Non-inline author stylesheet color contributions are not distinguished from
  user-agent link color when recording replacement color; the current mechanism
  recognizes font color attributes and inline styles.
* Author-level color or underline on an anchor itself is not distinguished
  from user-agent link presentation.
* Font-size loose equivalence currently uses the default no-quirks base font
  size rather than the containing document's quirks state.
* Editing failures that were not observed passing in the two instrumented
  ranges remain expected failures.
* Whitespace canonicalization, full-selection formatting, mixed nesting, IME,
  clipboard rich-data fidelity, undo/redo, and cross-block editing remain open
  audit areas.
