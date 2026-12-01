# perf-harness — cross-engine JS benchmarking (banked from /tmp, fleet VM)

The harness behind gap-js-benchmark.md / gap-js-bisect.md / gap-gc-sweep-results.md.

## Contents
- `jsbench.html` — composite battery: numeric, string building, objects (alloc+access), json roundtrip, regex. Best-of-3 reps, `performance.now()`, results beacon to `/swlog` AND render into `<pre id="out">` (the dual path supports both feather beacon capture and chrome `--dump-dom` scraping).
- `jsbench2.html` — the bisect batteries: alloconly / accessheavy / megamorphic.
- `dripserver.py` — static file server + `/swlog` beacon sink (appends to `/tmp/swresults.log`), port 8912.
- `gcswcell.sh` — one-parameterized-cell runner: isolated profile, release binary, 14s budget, beacon capture, kill. `GCENV` env var carries the cell's feather env overrides.

## Running
```bash
cd <this dir> && setsid python3 dripserver.py > /tmp/drip.log 2>&1   # serve on :8912
# feather cell:   GCENV="FEATHER_GC_LOW=300 FEATHER_GC_HIGH=1000" bash gcswcell.sh mylabel
# chrome control: /opt/.devin/chrome/chrome/linux-*/chrome-linux64/chrome --headless=new --no-sandbox --disable-gpu --dump-dom http://localhost:8912/jsbench.html | grep -o 'JSBENCH [^<]*'
```

## Rules
- Measure on RELEASE builds only; sequential uncontended runs; repeat cells for noise control (fleet VM cross-boot variance observed at 30%+).
- Chrome beacons to `/swlog` too (pages fetch unconditionally) — control by sequencing and clearing the log, or use `--dump-dom` scraping for chrome instead.
- Results log lines arrive URL-encoded (`%3D` = `=`).
