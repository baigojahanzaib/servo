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

## Fix under test

Refine the guard: skip the direct placeholder only when the parent is both inline and an editing host. Ordinary editable inline formatting elements retain the prior placeholder behavior.

## Validation required

Nested inline editing-host probe must remain fixed; full insertText must eliminate the six regressions; delete/forwarddelete must retain the inc-274 fixes without regressions.
