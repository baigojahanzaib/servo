# Browser gap analysis §5 — engine performance vs big-4 (measured where possible)

Sources: feather docs/benchmarks.md measurements (Linux VM llvmpipe + macOS arm64 real GPU), published big-4 figures labeled approximate. The Linux VM numbers carry the software-GL tax (~65MB RSS, raster CPU inflation) — labeled throughout.

## Measured — where feather actually stands

### Cold start to first paint
| | feather | big-4 (published, approximate) |
|---|---|---|
| Linux VM, no GPU | **~296ms** | Chrome/FF/Safari warm-start-to-first-paint on real hardware: ~300ms–1s typical; cold binary-start can exceed 1–2s on HDD/scanning AV systems |

**Verdict: AT OR BETTER THAN big-4.** On-budget (<300ms) even without a GPU. This is a genuine feather strength — big-4 browsers carry decade-scale startup baggage (profile init, extension loading, session stores) that feather simply doesn't have.

### Idle CPU
| | feather | big-4 |
|---|---|---|
| static page | **0.0%** | Chrome/FF idle at ~0.5–3% on real pages (background timers, memory pressure heuristics, telemetry) |
| hidden animated page | **0.0%** | big-4 throttle to 1Hz but never zero — animated hidden pages still cost measurable CPU |

**Verdict: BETTER THAN big-4 — the differentiator is real.** The hidden-document gates (no rendering steps, no image decode when hidden) are stronger than any big-4 throttling. This is the "idles like a native app" budget actually delivered.

### Idle RAM (the weak spot)
| | feather | big-4 (published approximate) |
|---|---|---|
| single DDG tab, Linux VM llvmpipe | 420MB | Chrome single-tab idle: ~150–300MB typical on real hardware; Firefox similar or slightly lower; Safari lowest on macOS |
| single DDG tab, macOS real GPU | 398MB | same comparison |
| projected real-GPU | ~215–255MB (llvmpipe tax removed) | — |

**Verdict: WORSE than big-4 today, within reach of parity.** Even the projected ~215–255MB sits at the top of the comparison range, not below it. The servo runtime floor (~180MB) is the structural problem — SpiderMonkey + stylo + webrender each carry large fixed costs. The <150MB budget is NOT met and requires runtime-floor work, not more reclaim levers (the reclaim levers are done — churn growth is bounded).

### Multi-tab memory scaling — genuine architectural win
| | feather | big-4 |
|---|---|---|
| 4 heavy tabs all resident | 1287MB (vs stock servo 2503MB — feather halves it) | Chrome: site isolation means per-site process overhead, 4 heavy tabs typically 1.5–3GB |
| 5-tab lazy restore | 214–312MB | no big-4 equivalent — Chrome/FF restore all tabs eager-resident or discard-heavy with reload-on-focus cost |

**Verdict: BETTER than big-4 in shape.** Lazy restore + hidden-tab shedding (surfaces + layout trees dropped) beats what big-4 do — their tab discarding is cruder and reload-heavy. Feather's scaling curve is structurally flatter.

### Navigation churn (session memory growth)
30 navs, macOS: feather full-stack grows 411→2299MB with bounded sawtooth vs stock servo's monotone 411→3355MB. No published big-4 apples-to-apples figure, but Chrome/FF long-session stability is mature — they do not grow unboundedly. **Verdict: bounded but not yet big-4-tight; the floor after churn is higher than it should be.**

## Unmeasured — honest gaps in the performance picture
1. **JS throughput — MEASURED 2026-12-01, expectation REFUTED** (§5a/§5b): numeric compute 2.5x FASTER than chrome, strings faster, regex parity, object allocation 1.7x behind after tuning plateau (upstream-scale residual). The JS engine is competitive-to-faster.
1b. **DOM mutation throughput — MEASURED, this is the real gap** (§5c/§5d): 4-8x slower than chrome across all mutation shapes; bisect pins per-node structural cost (not FFI, not JS). Speedometer-shaped mixed churn 7.7x. **This is the single largest real-world perf gap — modern interactive sites are DOM-mutation-bound.**
2. **Raster/scroll fps**: no frame-pacing measurements exist. Anecdotal: scrolling works but llvmpipe numbers are meaningless; real-GPU raster throughput vs Chrome's mature compositor (decades of driver-specific tuning) is unknown-but-probably-behind.
3. **Page-load wall time on real sites**: never measured against big-4 on identical hardware/network. The crawler sweep data is qualitative (renders/doesn't), not timed.
4. **WebGL throughput**: exists but never benchmarked.

## Performance verdict summary
- **Strengths**: cold start (at parity-or-better), idle CPU (structurally better), multi-tab memory scaling (structurally better shape).
- **Weaknesses**: idle RAM floor (behind, needs runtime-floor work), DOM mutation cost (measured 4-8x — the biggest risk); JS throughput measured competitive-to-faster, raster tuning (unmeasured, expected behind), page-load wall time (unmeasured).
- **Net**: feather is already better than big-4 on exactly the dimensions it was designed for (idle behavior, memory scaling shape) and unproven-or-behind on exactly the dimensions users feel during active use (JS speed, raster, load time). The measurement gaps themselves are a finding: no performance CI exists at all — regressions land undetected.
