# inc-238 — editing/input fidelity probe and font-size restoration defect

## Scope

Appendix H left modern editing fidelity unverified even though the `execCommand`
surface is broad. This increment measured both script-driven and trusted-input
`beforeinput`/`input` behavior in the release shell.

## Event-order verdicts

Script-driven `execCommand` in a `contenteditable` host produced the expected
synchronous event sequence:

```text
insertText events=beforeinput/insertText/XYZ/true/true/true|input/insertText/XYZ/false/true/true
canceled insertText: return=false, beforeinput only, DOM unchanged
bold events=beforeinput/formatBold/null/true/true/true|input/formatBold/null/false/true/true
```

Fields are `type/inputType/data/cancelable/composed/isTrusted`. Trusted keyboard
input through the Linux shell also produced the expected sequence:

```text
x: beforeinput(insertText,data=x,cancelable) -> input(insertText)
z: beforeinput(insertText,data=z,cancelable), no input after preventDefault
Backspace: beforeinput(deleteContentBackward) -> input(deleteContentBackward)
Enter: beforeinput(insertParagraph) -> input(insertParagraph), html abc<div><br></div>
```

So the basic editing-event architecture is real, cancelation-aware, and not a
stub. This closes the presence-versus-function question for the basic path; IME,
clipboard rich-data fidelity, undo/redo, and cross-block edge cases remain open.

## Defect found: replacement insertion manufactured `<font size="7">`

A plain full-selection replacement inserted incorrect legacy font markup:

```text
initial html: hello
document.execCommand('insertText', false, 'X')
servo html before fix: <font size="7">X</font>
chrome html:             X
```

The same defect corrupted preservation cases:

```text
input                         servo before fix              chrome
<font size="4">hello</font>   <font size="1">X</font>       <font size="4">X</font>
<b>hello</b>                  <font size="7"><b>X</b></font> <b>X</b>
<span style="font-size:24px">hello</span>
                              <font size="7">X</font>        <span style="font-size:24px">X</span>
```

Instrumenting `restore_states_and_values` showed that the recorded font-size
override and the inserted node's effective value already agreed (`16px` versus
`16px`, `4` versus `4`, or `24px` versus `24px`), but the restoration action ran
anyway whenever no document-level value override existed.

## Root cause and fix

The font-size restoration condition treated absence of a value override as
inequality:

```rust
value_override != optional_string
```

`None != Some("16px")` is true, so the first clause fired even though the spec
only applies that clause when a value override exists. The second clause already
handles the no-override case by comparing the node's effective value. The fix
therefore gates the first clause with `value_override.is_some()`.

This is especially costly because the later legacy-font conversion is lossy in
this implementation: pixel strings such as `16px` do not parse as integers and
fall back to size 7, while a font-element size value such as `4` is misread as
4px and becomes legacy size 1. Avoiding the spurious action fixes the common
replacement path without needing to reinterpret those values.

Validation and remaining conversion-edge limitations are recorded below after
exact-commit release testing.

## Exact-commit release validation

Release build: exit 0. Plain replacement matrix now matches Chromium's shape:

```text
initial qv= computed=16px html=hello
after-single-replace qv=3 computed=16px html=X
after-multi-replace qv=3 computed=16px html=XYZ
after-collapsed-insert qv=3 computed=16px html=helloZ
after-empty-insert qv=3 computed=16px html=A
```

Formatting-preservation matrix after the fix:

```text
plain  => X qv=3
font4  => <font size="4">X</font> qv=4
bold   => <b>X</b> qv=3
span24 => <span style="font-size:24px">X</span> qv=5
```

A stricter delete-then-insert sequence also preserved the formatting wrappers
and produced the same final shapes:

```text
plain  delete=<br> final=X qv=3
font4  delete=<font size="4"><br></font> final=<font size="4">X</font> qv=4
bold   delete=<b><br></b> final=<b>X</b> qv=3
span24 delete=<span style="font-size:24px"><br></span> final=<span style="font-size:24px">X</span> qv=5
```


No browser process crashed in any probe.

## Remaining limitations

- The lossy legacy-font conversion path still exists for cases where restoration
  really must reapply a font size rather than avoid a spurious action. In
  particular, pixel strings are not parsed as pixel lengths and bare font-element
  digits are ambiguous with pixel counts. This increment deliberately avoids
  broadening that conversion without more coverage.
- `createLink` restoration has a similar-looking override comparison shape but
  was not changed or validated here.
- The editing suite still has many WPT expected failures around selection
  boundaries, whitespace canonicalization, links, and mixed inline formatting.
  This fix addresses the common full-selection replacement path and simple
  wrapper preservation, not the whole suite.
- IME composition, rich clipboard paste, undo/redo, and cross-block editing
  remain unverified.
