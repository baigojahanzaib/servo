# inc-359: native list item levels

## Status

Fixed and validated on Linux AT-SPI.

## Defect

Native nested list items did not expose list nesting depth through AccessKit/AT-SPI.
`aria-level` was also only applied to headings, even though `listitem` supports the
same explicit ARIA level semantic.

## Fix

The accessibility tree now resolves list structure after all damaged nodes have been
updated. For each native or ARIA `listitem`, it counts nested list containers and
infers the zero-based AccessKit `level` as nesting depth minus one. A positive
explicit `aria-level` value takes precedence using the ARIA-to-AccessKit one-based
to zero-based conversion.

The unit coverage checks:

- outer native list item: level 0
- nested native list item: level 1
- explicit `aria-level="4"` list item: level 3

## Exact validation

Release shell validation used `wltest/listlevel.html` through AT-SPI:

```text
list item '' ... attrs=level:1,posinset:1,setsize:2
  list item '' ... attrs=level:2,posinset:1,setsize:1
list item '' ... attrs=level:4,posinset:2,setsize:2
```

AT-SPI object attributes are one-based, matching the zero-based AccessKit values
above. Exact accessibility-test compilation and the release shell build pass.
