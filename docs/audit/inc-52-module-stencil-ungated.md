# Audit increment 52 — module stencil-compile wedge closed, path ungated (windows lane)

## Verdict

FLEET item 6 closed: the stencil-compile wedge (`CompileModuleScriptToStencil`
hanging on any module content, isolated in servo#264 and worked around by
env-gating the path off) was the FFI return-ABI mismatch pinned in
sec-win36/servo#305. The per-platform ABI shim (#319 + the windows MSVC-mangling
fix #344) already in tree handles the calling convention correctly — the wedge
does not reproduce with the shim in place.

## Evidence (windows, release binary)

- `SERVO_MODULE_STENCIL=1` trivial inline module with a static import:
  executes correctly (`window.MOD` set, dependent binding resolved) — zero
  wedge, zero panic.
- Same flag on github.com (module-heavy production SPA): page reaches
  `readyState complete` with react hydration markers present — zero panics.
- Both probes run against devtools-port-isolated instances after discovering
  probe contamination from zombie feather processes sharing the default
  devtools port.

## Change

Default flipped: the stencil path now runs unless `SERVO_MODULE_STENCIL_OFF`
is set (escape hatch preserved). This restores the module half of the bytecode
caching perf win — modules were 100% of github/MDN JS per the original arc's
measurements and were entirely uncached while gated.

## Harness lessons (symptom-index)

- symptom: probe results inconsistent/impossible across runs → suspect zombie
  feather instances: probes sharing devtools port 12345 answer for whichever
  instance bound it first; the singleton pipe (per-USERNAME) does not protect
  devtools. Fix: unique FEATHER_DEVTOOLS port per probe + verify census.
- symptom: feather-ui.exe process count growing across probe loops → expected;
  kill-loops must verify termination, not just issue taskkill (7 zombies
  accumulated in one session segment).
- negative result: absence of `[bytecode-cache]` log lines for tiny modules is
  expected — the cache heuristic never caches scripts < 1 KiB.
