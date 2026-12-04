# inc-295 — github.com racy silent crash: root-caused to mozjs GC root-tracing machinery

## Summary

The scoreboard-red "github.com webgl/crash class" defect is a **racy memory-safety crash inside
mozjs garbage-collection root tracing**, not WebGL, not ANGLE, not media. Captured, unwound,
disassembled, and symbolized end-to-end on 2026-12-04. The crash kills the whole browser process
silently in ~40% of cold github.com boots, early in the load (heavy CSS/JS parse phase), because
that is when the first large GCs run. Any sufficiently JS-heavy site plausibly triggers it; the
single-probe surveillance loop had a survivorship blind spot to this class (probes that crashed
were previously miscounted as cold-boot-variance blanks).

## Reproduction

- `work/ghbattery.sh`-style battery: boot github.com cold, wait 55-60s, repeat. ~2/5 die.
- bash exit signal: Segmentation fault. No panic message, no rust backtrace — a hard AV.
- Survivors proceed to play video and run fine indefinitely. Not deterministic.

## Dump capture methodology (the heisenbug)

The crash **vanishes under any live debugger**: procdump attached at launch or post-launch
(`-w`) yielded 12/12 no-crash runs versus ~2/5 bare. This is a timing-sensitive race.

Working capture path (zero timing interference):

1. `procdump -accepteula -i C:\<dumpdir> -ma` — registers procdump as the AeDebug
   just-in-time postmortem debugger. It fires only *after* the fatal exception.
2. Run the bare battery; dumps land in the registered directory on crash.
3. Native WER is unusable on the Windows VM (`WerSvc` was disabled system-wide plus master
   `Disabled=1` in the WER registry key; even after re-enabling, no dumps are written —
   including for trivial deliberate test crashes. Not worth further repair; AeDebug works.)

## Forensic findings

All from `feather-ui.exe_261204_052500.dmp` (full-memory, ~1GB):

- Exception: `EXCEPTION_ACCESS_VIOLATION` (read) at **`feather-ui.exe+0x6ed2a0`** —
  inside the feather binary itself, not any DLL.
- Faulting instruction: `mov rax, [r13 + rsi*8]` inside a scan loop:
  `xor esi,esi; loop: inc rsi; cmp rsi,0x200; jae exit; mov rax,[r13+rsi*8]; shr rax,0x24; cmp eax,0x7ff …`
  — a forward scan over up to 512 qwords testing high bits of each word: object-graph marking shape.
- Faulting address `0xb579e00000` is **exactly the top end of the crashing thread's committed
  stack region** (`0xb579df4000..0xb579e00000`). The scan reads upward through stack memory and
  runs off the end — the thing it expects to find is absent or the bounds are wrong.
- The scan starts at r13 inside the thread's own stack, above rsp — i.e. it is scanning
  live/dead stack frames as if they were traceable memory.
- Process had 102 threads (parallel runtime); the crash thread had a small (~48KB) committed stack.

## Symbolization (PDB located — do not delete)

The release PDB survives at
`C:\Users\Administrator\feather\shell-new\target\release\feather_ui.pdb` (177MB) with its exe.
Validation: crash-region bytes in the shell-new exe are 99% identical to the crashed shipprobe
binary (identical faulting instruction) — symbols valid for this region. llvm-symbolizer requires
**full VAs** (`0x140000000` + rva).

Key symbolized frame: the scan function calls
`std::sys::thread_local::native::lazy::destroy::<core::cell::RefCell<mozjs::gc::trace::RootedTraceableSet>>`
— i.e. the crash function sits inside the mozjs rust-side **thread-local rooted-traceable
machinery** (`RootedTraceableSet`/`RootedTraceableBox`). Other frames in the scan chain are
flattened into `feather_ui::main` by heavy release inlining.

## Root-cause assessment

The mechanism chain:

1. rust-mozjs registers `trace_traceables` via `JS_AddExtraGCRootsTracer` (mozjs rust.rs:368).
   During GC, SpiderMonkey traces each entry of the thread-local `RootedTraceableSet`
   (`Vec<*const dyn Traceable>`) and any rooted objects, scanning object slots / traceable memory
   for tagged values — the observed bit-test scan loop.
2. The scan walks memory pointed at by rooting data structures. When it reaches into the native
   thread stack and overruns the committed region, whatever it is chasing is a **stale or bogus
   pointer** — a rooted traceable (or an object reachable from one) whose backing memory is dead,
   corrupted, or never valid.
3. This is the same defect family as the service-worker rooting fixes (#580/#588 — bare JSVals
   across GC). Something registers or holds GC-traceable memory with a broken lifetime.

Why racy: GC timing is allocation-pressure dependent; whether the dangling region is still
committed/mapped when the scan arrives depends on thread scheduling and stack reuse.

Prime suspect patterns to audit (in order):

1. **Cross-thread `RootedTraceableBox` drop**: registration is in the *creating* thread's TLS;
   `RootedTraceableSet::remove` looks in the *dropping* thread's TLS and silently does nothing
   when absent (`None => return` in mozjs trace.rs). A box created on the script thread and
   dropped on any other thread permanently leaks a dangling fat pointer in the script thread's
   root set → next GC there dereferences dead memory.
2. A `Traceable`/`JSTraceable` impl that scans or references memory it does not own
   (custom trace implementations in components/script_bindings/trace.rs and dom/*).
3. Bare `JSVal`/`*mut JSObject` stored across GC in fleet-touched code paths (media/MSE,
   service workers, notifications) that the #580/#588 passes did not cover.

Note on mechanism (1): the scan overrunning the *stack* specifically suggests the traced memory
itself is stack-resident — more consistent with (2) or with roots whose targets are stack frames
(e.g. `rooted!` entries) being followed past their live range. All three produce the same shape.

## Immediate remediation options

- **Diagnostic build**: make `RootedTraceableSet::remove` fail loudly when the entry is absent
  (panic with thread ids), plus record creator thread id in the entry. Converts the silent leak
  into a pinpointed panic at the misuse site. Cheap: one crate, ~30min build.
- Audit pass over `RootedTraceableBox` usage for cross-thread movement (channel sends, task
  closures, `DomRoot` transfers).
- This class violates the "crashes must never kill the app" rule and affects arbitrary JS-heavy
  sites, so it outranks cosmetic backlog.

## Repro assets

- Dump: `work/werdumps/feather-ui.exe_261204_052500.dmp` (1GB — prune when dig closes)
- Unwinder: `work/unwind.py` (+`.pdata` x64), driver `work/unwind_driver.py`
- Battery: `work/ghjit.sh`; AeDebug registration persists per-machine
- Forensic banked state: `work/d3d11_mission_state.md` banked240-243b
