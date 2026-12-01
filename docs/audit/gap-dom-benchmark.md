# Browser gap analysis §5c — DOM-operation throughput: the REAL interactive-performance gap

*Speedometer-class measurement (vanilla todo-shaped DOM+JS batteries, `perf-harness/dommeter.html`). Answers the "speedometer-class confirmation" follow-up from gap-js-benchmark.md — and reframes the performance picture.*

## Numbers (ms, best-of-3 internal reps; lower better; noise-controlled across 2 boots each)

| battery | feather (release) | chrome 156 headless | ratio |
|---|---|---|---|
| add100x20 — create+append 2000 todo rows (li+checkbox+span each) | 33-37 | 4.7-4.8 | **~7x slower** |
| toggle500 — flip .checked on 500 inputs, 10 passes | 11.4-11.9 | 1.8-2.2 | **~6x slower** |
| classchurn — className+setAttribute on 300 rows, 20 passes | 13.8-14.7 | 3.5-3.6 | **~4x slower** |
| textupdate — textContent rewrites on 200 spans, 30 passes | 18.2-18.7 | 3.3-3.5 | **~5.4x slower** |
| del200 — removeChild teardown of 3000 rows | 47-54 | 6.9 | **~7x slower** |
| mixed — interleaved add/toggle/delete, speedometer-shaped | 13.1-14.6 | 1.8 | **~7.7x slower** |

## What this changes in the gap analysis
**This — not pure-JS throughput — is the dominant interactive-performance gap.** The pure-JS picture (§5a/§5b) was reassuring: compute faster, access at parity, allocation 1.7x behind. But real interactive-site feel is DOM-mutation-bound, and servo is **4-8x slower across every mutation shape**. Where a big-4 browser applies a framework render pass in single-digit milliseconds, servo pays 30-50ms — perceptible as sluggishness on exactly the SPA-class sites (gmail, github, twitter) that define daily-driver viability.

## Mechanism hypotheses (unverified, ranked by prior likelihood)
1. **FFI/reflector overhead per JS→DOM call**: every mutation crosses the mozjs↔Rust boundary; servo DOM nodes are refcounted Rust objects with higher per-node allocation+teardown cost than blink's C++ objects. The del200 result (pure teardown, 7x) supports per-node-cost dominance.
2. **Style invalidation cost per mutation**: servo marks invalidation synchronously in the script thread; blink's invalidation is cheaper-per-node. Neither engine pays layout here (no layout-forcing reads in the batteries), so this is invalidation-marking cost, not layout itself.
3. **No JIT-tier DOM bindings**: chrome's DOM bindings are statically generated C++ with inline fast paths; servo's go through generic reflector machinery.
4. Methodological caveat, honestly stated: feather ran with live compositing (Xvfb) while chrome headless does not composite. Compositor CPU competition cannot explain 4-8x on a 16-core VM, but a same-shape chrome-with-display control would tighten the comparison. The magnitude ordering is not in doubt.

## Consequences for strategy
- The GC/allocation tuning work (§5b, sweep results) is **second-order** compared to this: allocation is 1.7x, DOM mutation is 4-8x.
- A DOM-cost bisect (per-operation breakdown: createElement vs appendChild vs className vs textContent vs removeChild, measured individually) would pin whether the cost is per-CALL (FFI) or per-NODE (allocation/teardown) — one session, same harness. If per-call dominates, bindings-level batching or JIT-tier improvements are theoretical fixes but upstream-scale; if per-node dominates, the reflector allocation pattern is the target.
- This measurement should NOT trigger immediate architectural investment — it should **inform the multiprocess/perf roadmap** with the correct ordering: interactive DOM throughput is the number users feel.

## Harness
`perf-harness/dommeter.html` in-repo; same dripserver/beacon/dump-dom dual capture as the JS batteries.
