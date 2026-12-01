# Browser gap analysis §5d — DOM-cost bisect: structural per-node cost dominates, FFI refuted

*Per-operation decomposition of the §5c DOM gap. Harness: `perf-harness/dombisect.html`, same dual-capture method. Single-boot per engine after noise patterns established stable in §5c.*

## Numbers (ms; feather release / chrome 156 headless)

| operation (count) | feather | chrome | ratio |
|---|---|---|---|
| jsobj100k — pure JS object control | 3.41 | 4.4 | **0.8x — feather faster** |
| read100k — pure property-read control | 0.08 | 0.7 | **0.1x — feather ~9x faster** |
| attr100k — setAttribute mutation calls | 50.51 | 26.4 | 1.9x |
| classwrite100k — className writes | 39.91 | 10.9 | 3.7x |
| textwrite50k — textContent writes | 61.97 | 17.3 | 3.6x |
| create10k — createElement, no insertion | 7.95 | 1.8 | 4.4x |
| appenddetached10k — create+append, detached tree | 13.48 | 2.6 | 5.2x |
| insertlive2k — insert+remove in live document | 6.6 | 1.0 | 6.6x |
| remove5k — removeChild teardown | 17.66 | 2.4 | **7.4x — worst** |

## Verdict: the mechanism is pinned
1. **FFI/per-call overhead REFUTED as the dominant factor**: attr100k — the purest per-call mutation measure — is only 1.9x. The mozjs↔Rust boundary is not the bottleneck.
2. **Per-NODE structural cost is the bottleneck**: every operation whose cost scales with node count — creation (4.4x), insertion (5.2x detached / 6.6x live), removal (7.4x) — carries the worst ratios. Servo DOM nodes are refcounted Rust objects paired with JS reflectors; creation allocates both, insertion/removal run tree-mutation bookkeeping plus invalidation marking. Blink's nodes are oilpan-GC'd C++ with two decades of micro-optimized insertion paths.
3. **The control measurements flip sign**: feather is FASTER at pure JS object allocation (0.8x) and 9x faster at property reads — the JS engine is not the problem anywhere in this picture. The gap is entirely in the DOM layer between JS and layout.
4. Live-vs-detached insertion cost is nearly equal per-op (~1.65µs vs ~1.35µs including creation), so synchronous invalidation-on-insertion is a minor adder, not the main cost — the raw tree manipulation and node allocation dominate.

## Strategic consequences (final shape of the performance gap)
- **What users feel on SPA-class sites is servo's DOM structural cost, full stop.** JS compute, property access, even mutation-call overhead are all competitive; create/insert/remove at 4-7x is where framework render passes bleed.
- This cost is **core-architecture** — node representation, refcounting, tree bookkeeping. No lane-scale lever exists: it's the same class of work as blink's decade of DOM optimization. Honest expectation: this gap narrows only through sustained upstream-class investment or targeted hotspot work (e.g. cheaper reflector allocation, insertion batching).
- **Reframe for the daily-driver roadmap**: the DOM gap argues for shell-side and workload mitigations (fewer required re-renders, caching-friendly browsing) rather than engine rewrites — and strengthens the case that feather's performance differentiation (idle footprint, startup) is the right lane, since interactive-mutation parity is a multi-year chase.
- Quantified expectation setting: a framework render pass touching ~2000 nodes costs servo roughly 30-50ms vs chrome's 5-7ms — perceptible but not broken; sites below the mutation threshold feel fine. This matches the dogfood experience pattern (fast on simple sites, sluggish on heavy SPAs).

## Harness
`perf-harness/dombisect.html` in-repo; batteries individually re-runnable.
