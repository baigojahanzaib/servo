# Browser gap analysis §5a — JS throughput MEASURED: feather vs Chrome, same machine

*Fills the top measurement gap named in §5. Method: one benchmark page (numeric/string/objects/json/regex microbatteries, best-of-3 internal reps) run on both engines on the same VM, sequential uncontended rounds — feather release build (SpiderMonkey) vs the Chrome 156 binary on this box (V8, headless). Caveat: shared fleet VM — absolute numbers move with machine load; the RATIOS are the signal and were stable across rounds.*

## Numbers (ms, lower better; best-of-3 rounds each side)

| battery | feather release | chrome headless | feather/chrome ratio | verdict |
|---|---|---|---|---|
| numeric (sqrt/sin loop, 3M iter) | **37** | 90–104 | **~0.4x — feather 2.5x FASTER** | SpiderMonkey JIT genuinely strong here; consistent across 3 rounds (37/37/37) |
| string building/manipulation | **4** | 6 | ~0.7x — feather faster | competitive-or-better |
| objects (300k allocations + shape-diverse property access) | 69–73 | **17–22** | **~4x SLOWER** | the significant weakness — see below |
| json roundtrip (5000-object arrays ×200) | 863–1114 | 639–697 | ~1.3x slower | moderately behind |
| regex stress | 234–239 | 213–222 | ~1.1x | comparable |

## What this means — revision of the §5 expectation

The blanket expectation "JS throughput expected poor" is WRONG in shape. SpiderMonkey-in-servo is **competitive or faster than V8 on computation, strings, and regex** — the interpreter+baseline+optimizing pipeline works and the numeric result suggests JIT code quality is genuinely good on arithmetic kernels.

The weakness is specific and exactly where real-world JS lives: **object allocation + shape-diverse property access is ~4x behind V8**. Modern frameworks are object-and-megamorphic-call-site dominated, so interactive sites WILL feel slower — but the factor is single-digit, not order-of-magnitude. Combined with competitive computation, the honest expectation is "noticeably slower on heavy JS apps, fine on typical content" — not the existential risk the unmeasured guess implied.

## Follow-ups this measurement defines (in priority order)
1. **The objects battery deserves a bisect**: is the cost in allocation itself (GC pressure — SpiderMonkey nursery sizing) or in property access (IC quality/shape lookup)? Cheap refinement: split the battery. If it's allocation, `js_mem` tuning and nursery prefs are lane-scale levers.
2. **Speedometer-class real-framework benchmark**: the microbattery answer needs confirmation on framework-shaped workloads before tuning investments land. Harness cost moderate (speedometer is servable static content).
3. The numeric inversion (feather 2.5x faster) deserves one verification pass against a non-headless Chrome — headless V8 may tier differently; if it reproduces in windowed chrome it's real and worth understanding as a SpiderMonkey strength.
4. Performance CI still absent — this harness is the seed: one servable page + two beacons. Bank it into the crawler/benchmark infra when the next perf regression-hunting session opens.

## Reproduction
Page: /tmp/restylebench/jsbench.html on the fleet VM (session devin-d3790f631f184a44862d36d5fb5f39e4). Feather: release build target/release/feather-ui. Chrome: /opt/.devin/chrome headless --dump-dom. Results beacon to /swlog or render into DOM.
