# Audit increment 158 — `@counter-style`/`@font-palette-values` crash-class claim refuted

## Finding

The master table's correction note claims `@counter-style`/`@font-palette-values`
are "ABSENT (crash-class)". Probed with maximal hostile input — both at-rules
present simultaneously, `@counter-style` exercising every descriptor
(`system: fixed/cyclic`, `additive-symbols`, `speak-as`, `fallback`, `pad`,
`negative`, `prefix`/`suffix`, `range`), the custom style applied to a real
list, and `content: counter(item, thumbs)` in a `::before`:

**No crash, no hang — page loads clean, `CSS.supports` reports true, process
stable.** Chrome agrees on the supports verdict. The crash-class claim is
**stale** — presumably repaired in an upstream stylo sync since the note was
written.

## Residual (honest)

Paint-level application of the custom counter style to list markers is
unverified — the probe proves parse/acceptance/stability, not rendering
fidelity. No crash-class risk exists; worst case is counters render as
decimal fallback, a cosmetic-fidelity issue at worst. Row should move from
"ABSENT (crash-class)" to **present-stable, paint fidelity unverified** —
and crucially it comes off the crash-watch list.
