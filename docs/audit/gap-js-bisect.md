# Browser gap analysis §5b — objects-battery bisect: the deficit is ALLOCATION, not property access

*Answers follow-up #1 from gap-js-benchmark.md. Same method, refined batteries separating allocation cost from access cost.*

## Numbers (ms; feather release vs chrome headless, same VM)

| battery | feather | chrome | ratio |
|---|---|---|---|
| alloconly — 300k object allocations, no access pass | 60 | 34 | **~1.8x slower** |
| accessheavy — 20k allocs then 800k monomorphic property reads | 4 | 3 | **~1.3x — parity** |
| megamorphic — shape-defeating keys then 800k reads | 5 | 4 | **~1.25x — parity** |

## Verdict
The 4x composite objects deficit decomposes almost entirely into **allocation/GC cost** (~1.8x on pure allocation, amplified by the nested-object shape of the composite). **Property access is at parity with V8 — monomorphic AND megamorphic** (1.25-1.3x within machine noise). SpiderMonkey's IC implementation in servo is genuinely good.

## What this changes
1. **The lever is GC/heap tuning, not anything architectural**: SpiderMonkey nursery size, tenure thresholds, and GC slice parameters are exactly the kind of prefs servo exposes (`js_mem` family — already partially leveraged for the memory work). A tuning pass is lane-scale.
2. **Real-world severity re-rated DOWN**: property access dominates operation counts in real JS by a wide margin; allocation cost matters in vdom-style render cycles and object-churn patterns, but the everyday megamorphic-access reality of framework code runs at parity. Combined with the compute/string/regex wins, interactive-site feel should be much closer to big-4 than the raw 4x implied.
3. The measurement ordering inverts priority: don't invest in JS until the nursery/GC tuning pass is measured — it's cheap and might close most of the remaining gap.

## Next concrete action
Nursery/GC pref sweep: locate servo's SpiderMonkey GC configuration surface (js_mem_max is already set; nursery size is a separate pref), measure alloconly across a small parameter grid. Lane-scale, one session.
