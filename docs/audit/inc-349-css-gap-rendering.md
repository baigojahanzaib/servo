# inc-349: CSS gap rendering audit

Status: audited; no `gap` rendering defect found.

## Empirical validation

Fixture: `/home/ubuntu/wltest/cssgap.html`, exercised through the Feather shell
after document completion with GUI-frame-generating pointer motion. Earlier
probe attempts that wrote `/tmp/feather-eval.js` before the webview was ready,
or while no GUI frames ran, were infrastructure artifacts and are not evidence.

Observed layout output:

```text
flex: width=120 height=37
  children at (0,0), (70,0), (0,27), (70,27)
grid: children at (0,47), (80,47), (0,72), (80,72)
shorthand flex gap: children at (0,92), (32,92)
```

For the flex fixture (`column-gap:20px`, `row-gap:17px`, two 50px items in a
120px-wide wrapping row), x positions 0/70 prove the 20px column gap and y
positions 0/27 prove the 17px row gap. For the grid fixture
(`column-gap:30px`, `row-gap:15px`), x positions 0/80 prove the column gap and
the 25px vertical pitch for 10px-tall items proves the 15px row gap. The
`gap:12px` shorthand places 20px items at x positions 0/32. This matches the
expected geometry exactly.

Static implementation evidence is consistent with that result: Servo parses and
serializes `row-gap`/`column-gap`/`gap` in
`components/style/values/specified/align.rs` and
`components/style/properties/longhands/box.mako.rs`, stores the values in both
flex and grid box style data, and consumes them during layout in
`components/layout/flexbox/layout.rs` and `components/layout/fragment.rs`.

## Conclusion

`gap` is not a current Linux rendering-completeness defect in the simple flex,
wrapping-flex, grid, or shorthand cases tested. Any future gap failure should be
reproduced with a more specific fixture rather than treating the whole feature
as unimplemented.
