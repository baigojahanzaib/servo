# inc-108 — modern CSS feature matrix: all six pass

Date: 2026-12-03. Lane: windows. Probe: computed-style verification of modern CSS adoption features.

## Results (fresh release binary, exact rgb assertions)

| feature | result |
|---|---|
| `:has()` selector | CORRECT — `.card:has(img)` applies exactly when img present, not without |
| container queries | WORKS — `@container (min-width: 200px)` applies |
| `@supports selector()` | WORKS |
| CSS nesting | WORKS — `.nesting { .inner {} }` applies |
| cascade layers | CORRECT — unlayered style correctly beats layered (spec ordering) |

Servo's style engine is genuinely current-generation: the five highest-adoption-pressure
modern CSS features all conform. This materially de-risks modern-site rendering beyond
the clip-path work — the CSS feature gap list is now effectively: path()/shape() clipping
(low frequency) and long-tail refinement.
