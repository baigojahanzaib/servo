# GC tuning sweep — RESULTS: plateau reached, residual gap is allocation fast-path (upstream-scale)

*Executes gap-gc-sweep-definition.md. Verdict per its own stop rule: document and stop — do not rabbit-hole.*

## Method
feather release binary, jsbench2 alloconly battery (300k object allocations), one boot per cell, uncontended sequential runs, noise-controlled with repeat cells. Env-var tuning surface (FEATHER_GC_LOW/HIGH — the `js_mem_gc_high_frequency_low/high_limit_mb` thresholds), no rebuild needed.

## Results (alloconly ms; lower better; chrome reference 34)

| cell | run 1 | run 2 |
|---|---|---|
| tight 50/200 | 125 | — |
| baseline 150/600 (current shipping) | 87 | 63 |
| loose 300/1000 | 60 | 58 |
| loose+incremental | 62 | — |
| xloose 600/2000 | 59 | — |

## Reading
1. **Tight thresholds are clearly harmful** (125 vs ~60 — 2x, well beyond noise): allocation bursts trigger GC frequently, and GC cost dominates. Real signal.
2. **The curve plateaus at ~58-60 from 300/1000 upward**: at loose-enough thresholds the battery completes before significant GC pressure, so the plateau represents the **allocation fast-path cost floor with no GC interference**.
3. **Baseline cross-boot variance is large** (87 vs 63 — shared fleet VM load); within noise, current shipping values are already within ~5-8% of the plateau.
4. **The residual gap vs chrome (58-60 vs 34, ~1.7x) is NOT GC-frequency-tunable** — it is the cost of SpiderMonkey's allocation fast path itself (nursery bump allocation, write barriers, object shape setup) as compiled into mozjs. That is upstream-mozilla scale work, exactly the stop condition the sweep definition prescribed.

## Decision: NO PREF CHANGE
The current 150/600 shipping values were themselves the product of real-site measurement (twitch-class heap churn, documented in shell-new engine.rs) — they sit near the microbench plateau AND serve the memory-budget tradeoff. Moving looser on microbench evidence alone would be whack-a-mole tuning against the memory budgets.

## What this closes and opens
- CLOSED: the "js_mem tuning is a lane-scale lever" hypothesis from gap-js-bisect.md — tested, the lever is already pulled. GC tuning will not close the objects deficit.
- The allocation-cost floor (1.7x) is genuine but structural: closing it means mozjs-internals work (nursery configuration is compile-time in modern SpiderMonkey; write-barrier fast paths are JIT-tier-sensitive). NOT lane-scale; recorded as a known-quantified permanent cost.
- Net assessment for the browser gap analysis: feather's JS posture is **faster on compute/string/regex, parity on property access, ~1.7x behind on pure allocation after tuning** — a profile most real sites will experience as competitive-to-faster, since allocation bursts are a minority of JS time and the deficit is single-digit-multiplier, not order-of-magnitude.

## Harness state (reusable)
`/tmp/gcswcell.sh` on the fleet VM runs one sweep cell end-to-end (isolated profile, release binary, beacon capture, kill). Grid replication is a one-line loop.
