# Increment 189 — subgrid verified: definite-tracks work, indefinite (fr) tracks degrade

## Probe matrix (real display, release binary)

| case | outer tracks | result |
|---|---|---|
| column subgrid, mixed tracks | `200px 1fr 100px` | FAIL — sub-items stack full-width, no alignment to outer tracks |
| column subgrid, definite | `200px 300px 100px` | WORKS — sub-items align horizontally to outer track widths |
| row subgrid | `60px auto 40px` | indistinguishable visually (rows stack naturally) |

Chrome reference on the mixed-track case: correct subgrid alignment — confirms
the feather failure is genuine, not a probe artifact.

## Root cause is known and documented in the code

`components/layout/taffy/stylo_taffy/wrapper.rs`: subgrid adoption is
annotated "phase-1: definite parent tracks only". The pref
`layout.css.grid-template-subgrid-value.enabled` is already true by default —
parsing and the definite-tracks path are enabled and working. What is missing
is adoption across intrinsic/indefinite parent tracks (`fr`, `auto`, content-
sized) — the common case in real design systems, unfortunately: subgrid is
typically used inside fluid grids.

## Impact + sizing note

Real-world: modern grid-based design systems increasingly use subgrid for
card/component alignment, almost always in fluid (fr/auto) grids — the exact
case that degrades. The degradation is graceful (content remains readable,
stacked) but layout-fidelity visibly wrong.

Sizing: the indefinite-tracks adoption is inside taffy/stylo integration in
servo's vendored taffy — upstream taffy itself does not implement subgrid at
all (servo's adoption layer is a servo-side extension). Extending it to
indefinite tracks means resolving parent intrinsic track sizing before child
adoption — genuinely architectural within the layout crate, likely multi-day.
Defer candidate unless a scoreboard site depends on it; document as the
phase-2 scope.
