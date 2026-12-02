# Audit Increment 177 — SW wedge FIXED; spotify crash dig state

## Resolution of the telegram defect (inc-174/inc-175)

The waitUntil GC-hazard fix (separate PR, branch devin/1796306000-sw-gc-fix)
is **verified**: web.telegram.org boots to its full QR login screen on the
fixed binary. Before: permanent blank white page, body height 0. The root
cause was exactly the mechanism hypothesized — `take_extended_promises`
drained GC-traced `Heap` cells into bare `JSVal`s; any GC before use left
dangling pointers. ebay regression clean.

## Spotify crash dig state (open)

The open.spotify.com whole-process access violation (inc-176) **persists
after the SW fix** — it is a different call site. Established facts:

- Faulting instruction resolved from an 802MB procdump capture: inside
  SpiderMonkey `JS::IsPromiseObject` (`JSObject::is`, ProxyObject.h:141,
  called from jsapi.cpp:2917) — a bad object handle is being dereferenced.
- EME eliminated: `requestMediaKeySystemAccess` rejects cleanly
  ("operation is not supported"), no crash, on a control page.
- The serviceworker `postMessage` transfer paths use correct `auto_root!`
  guards — eliminated as the same-pattern hazard.
- The crude stack-scan approach bottoms out: real progress needs a proper
  x64 stack unwind of the faulting thread.

## Dig options for the fix session (costed)

1. **Install cdb** (Windows SDK debugging tools, ~150-300MB): procdump-style
   repro under cdb gives the authoritative native stack in one run.
2. **Pure-python x64 unwinder**: parse feather-ui.exe's `.pdata` unwind info
   and walk the preserved dump (`work/crashdumps/*.dmp`, thread 3724) — no
   downloads, ~100 lines, medium effort.
3. Hypothesis crawl continuation: Web Audio API / MediaSession / audio
   element paths untested — each cheap but low hit-rate without the stack.

## Rig available in feather work/ (windows lane)

- `procdump/procdump64.exe` — catches AVs: `-accepteula -e -ma -x <dir> <exe>`
- python `minidump` pip package — parses dumps
- `llvm-symbolizer` at `C:\Program Files\LLVMin` — resolve offsets with
  preferred base 0x140000000 added to module offsets, against
  `shell-new/target/release/feather-ui.exe` (PDB beside it)
- `caplog.py`, `verify_swfix.py`, `mancap.py` probe harnesses
