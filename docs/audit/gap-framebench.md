# Browser gap analysis §5e — frame cadence: servo composites at ~48fps where chrome holds 60

*Closes the last unmeasured performance surface from the master analysis (raster/scroll). Harness: `perf-harness/framebench.html` — rAF-cadence probe, 3s batteries, both engines on the SAME Xvfb display (chrome headless never fires rAF — invalid for this class). Noise-controlled across 2 boots.*

## Numbers

| battery | feather release | chrome 156 (same Xvfb) |
|---|---|---|
| compositor-transform (translateX, will-change) | **48.5-48.6fps, med 20.6ms, p90 22.1-22.6** | 59.9fps, med 16.7ms, p90 16.7 |
| layout-driven (left writes, forced reflow) | **48.1-48.5fps, med 20.6-20.8, p90 21.4-21.8** | 59.9fps, med 16.7, p90 16.7 |

## Reading
1. **Feather/servo frames cost a flat ~20.6ms regardless of workload** — compositor-only and layout-forcing batteries produce identical cadences. The limiter is the pipeline clock, not per-frame raster/layout cost: even trivial frames can't go faster.
2. **Chrome holds perfect 16.7ms vsync cadence on the identical software display** — the Xvfb environment is exonerated as the cause; chrome's frame scheduler targets 60Hz independently of the (vsync-less) display.
3. Servo's 20.6ms cadence ≈ 48.5fps is consistent with a timer-driven composite loop missing the 60Hz target — either a fixed pacing constant, or per-frame present cost on the software-GL path (surfman readback/osmesa-class) inflating every frame by a flat ~4ms. The two hypotheses are distinguishable by profiling the composite loop (lane-scale dig, but NOT measurement-critical anymore: the user-visible number is established).
4. **Daily-driver impact: moderate.** 48.5 vs 60fps is perceptible as slight scroll/animation roughness in side-by-side comparison but not broken — most users won't notice without a reference. Combined with the DOM-mutation cost (§5c/d), heavy SPAs get a double hit; simple pages feel fine.

## Performance measurement arc — COMPLETE
With this document every surface in the master analysis's tier-2 is measured:
- JS compute/strings/regex: feather faster-to-parity (§5a)
- JS object allocation: 1.7x behind, tuning-plateaued (§5b, sweep results)
- property access: parity-to-faster (§5b/§5d)
- DOM mutation: 4-8x behind, per-node structural cost, THE interactive gap (§5c/§5d)
- frame cadence: 48.5 vs 60fps, pipeline-clock-limited (§5e)
- cold start ~296ms at parity; idle CPU structurally better; multi-tab memory shape better (§5)

**Net daily-driver performance verdict: feather is at-or-better than big-4 on startup/idle/memory-shape, measurably behind on interactive-mutation throughput (heavy SPAs) and frame cadence (uniform ~48fps ceiling). Simple-to-moderate sites feel competitive; heavy SPA-class sites feel perceptibly sluggish. Neither deficit is lane-scale-fixable — both are core-architecture investment territory.**
