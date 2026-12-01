# GC tuning sweep — execution-ready definition (answers gap-js-bisect.md next-action)

## Config surface (verified, components/script/runtime/script_runtime.rs:780-850)
SpiderMonkey GC is tuned through `JS_SetGCParameter` driven by servo's `js_mem_gc_*` pref family (components/config/prefs.rs:353-372). The knobs that matter for allocation-cost tuning:

| pref | JSGC key | tuning relevance |
|---|---|---|
| js_mem_gc_high_frequency_time_limit_ms | HIGH_FREQUENCY_TIME_LIMIT | how much heap growth triggers GC under churn — THE nursery-behavior-adjacent knob for allocation bursts |
| js_mem_gc_high_frequency_heap_growth_min/max | LARGE/SMALL_HEAP_GROWTH | growth factors during high-frequency GC |
| js_mem_gc_low_frequency_heap_growth | LOW_FREQUENCY_HEAP_GROWTH | idle-shape growth |
| js_mem_gc_incremental_enabled / slice_ms | INCREMENTAL_GC / SLICE_TIME_BUDGET | pause-vs-throughput tradeoff |
| js_mem_gc_per_zone_enabled | PER_ZONE_GC | granularity |
| js_mem_gc_malloc_threshold_base_mb | malloc bytes trigger | external alloc pressure |
| js_mem_max | MAX_BYTES | already tuned for memory work — interacts |

Note: nursery SIZE itself is compile-time-fixed in modern SpiderMonkey (no runtime param) — runtime tuning works through the growth/trigger parameters above, which is what controls how often allocation bursts hit GC.

## Sweep protocol (one session, lane-scale)
1. Release build REQUIRED (ratios measured on release only — rule).
2. Harness: jsbench2.html alloconly battery + jsbench.html objects composite (both already exist on dripserver).
3. Grid (feather release binary, one boot per cell, pref override via feather prefs.txt or env — verify the override path first: shell-new prefs.rs):
   - baseline (current prefs)
   - high_frequency_time_limit_ms: 500 / 1000 / 2000 (default 1000 upstream)
   - high_frequency_heap_growth_min: 50 / 150 / 300
   - incremental on/off (pause-vs-throughput comparison — non-incremental may actually WIN the alloconly microbench while hurting interactivity; measure both alloconly AND the accessheavy battery as the interactivity proxy)
4. Acceptance: any config closing alloconly toward <45ms (vs baseline 60, chrome 34) without regressing accessheavy/regex — land as the new default pref values with the measurement table in the commit.
5. If nothing moves the needle: the cost is inside SpiderMonkey's allocation fast path itself (tenuring, write barriers) — that's upstream-mzjs scale, document and stop. Do not rabbit-hole.

## Timeboxing
Half a session maximum. The bisect already delivered the actionable insight (allocation not access); the sweep is upside capture, not critical-path.
