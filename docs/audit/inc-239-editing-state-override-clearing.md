# inc-239 — editing state override clearing

## Defect

`Document::set_state_override` inserted into `state_override` when given a
boolean, but cleared `value_override` when given `None`. The only in-tree use
of the clearing path is the subscript/superscript mutual-exclusion logic, so
the bug was directly observable with collapsed editing selections:

```text
initial    sub=false sup=false
after-sub  sub=true  sup=false
after-sup  sub=true  sup=true   # servo before fix
```

Chromium's corresponding state sequence is `sub=false, sup=true` after the
superscript command. The stale subscript override therefore made
`queryCommandState("subscript")` lie and left incompatible formatting states
active at the same time.

## Fix

Clear `state_override`, not `value_override`, in the `None` branch. This also
avoids accidentally discarding an unrelated value override for the same command.

Exact release validation is recorded below.

## Exact-commit validation

Release build: exit 0. The collapsed-selection probe now matches Chromium:

```text
initial     sub=false sup=false html=
after-sub   sub=true  sup=false html=
after-sup   sub=false sup=true  html=
after-insert sub=false sup=true html=<sup>x</sup>
```

The browser remained alive with no panic.
