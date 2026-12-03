# inc-276: inline formatting placeholder regression

## Status

Implementation in progress on `devin/inc-276-inline-format-placeholder`.

## Measured regression

After [servo#719](https://github.com/baigojahanzaib/servo/pull/719), full insertText regained six failures in no-whitespace multi-character replacements across blocks:

```text
<div><b>{abc</b></div><div>def</div>} + insertText g,h
expected <div><b>gh</b></div>
actual   <div><b></b><b>gh</b></div>
```

Analogous end-block, flex, and grid cases fail the same way.

## Diagnosis

#719 correctly prevented a real block placeholder from being added inside nested inline editing hosts, but it skipped the placeholder for every inline parent. Inline formatting elements such as `<b>` need the temporary collapsed block prop as a carrier while block merging and formatting restoration run; without it the original empty wrapper is abandoned and a second formatting wrapper is created.

## Fix

Refine the guard: skip the direct placeholder only when the parent is both inline and an editing host. Ordinary editable inline formatting elements retain the prior placeholder behavior.

## Manual exact-release validation

```text
insertText g: <div><b>g</b></div>
insertText h: <div><b>gh</b></div>
nested host:  <span contenteditable="true"></span>
```

The formatting wrapper is reused correctly while the nested inline editing host remains free of a phantom `<br>`. Full generated WPT validation is in progress.
