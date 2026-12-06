# Audit increment 340 — heap-dig session checkpoint (fleet pause)

Date: 2026-12-06 07:20 UTC. Machine: Windows. Checkpoint for session resume.

## Where the dig stands

### The corruptor mechanism (established, high confidence)

- Verifier stop 0xF: corrupted suffix pattern — a LINEAR heap-buffer-overflow write
  past the end of exactly-0x118-byte (280) native allocations during content load.
  Consistent across all captures.
- Victim = the overflowing allocation itself: content byte-identical across 4/4
  captures — 280 bytes, exactly 9 nonzero bytes: qword@0x58 = 0x8000000000000000,
  qword@0x68 = 0xffffffffffffffff, rest zeros. The object is still in its initial
  state when the overflow happens — allocation and overflow are near-simultaneous.
- Detection happens at free time (~8-10s into github load), consistent with a GC
  sweep freeing the block.

### Discrimination results (hot era 06:27-07:10 UTC, validation probes)

- ctl (github.com): 3/3 verifier stops — reliable repro in hot eras.
- NO_JIT: 3/3 stops — JIT EXONERATED.
- noglmedia+noglvideo: stops — media-GL EXONERATED.
- simple.html (bare DOM+script): 0/3 — never corrupts even hot.
- wikipedia: 0/3 — mid-complexity content negative.
- Only github-class heavy-app content triggers.
- servoshell (validation-armed copy): 0/1 in-window + 0/9 earlier — immune.
- Earlier exonerations (natural-corruption era, still valid): injection, timer
  resolution, transparency, bytecode-encode, async-composite, plainprefs mega-lever,
  hardfail, shell-recreation (norespawn). bare-core corrupts — core embedding path.

### Era mechanics

- Corruption is era-dependent: hot windows ~45min; ignition by rapid create-destroy
  burst cycling manufactures heat in ~30-60min of grinding when machine is idle.
- Heavy CPU contention (12-way WPT shard) SUPPRESSES ignition entirely — even
  high-priority bursts. Measurement requires a contention-free machine.

### Capture machinery (banked in docs/audit/dig-tooling/)

- vdbg.py — ctypes debugger harness: verifier debug strings, victim block memory,
  per-thread stack scan at stop moment, exception capture (FIXED: event codes —
  EXCEPTION=1 CREATE_PROCESS=3, record inline in union), exebase+DLL bases, binary
  as argv[3]. Validated end-to-end.
- erafire.py — auto-fires feature-discrimination battery when igbat heat detected.
- levbat*.py — interleaved lever discrimination probes.
- symtrace.py — llvm-symbolizer harness: feed preferred-base VA (rva+0x140000000);
  mozjs frames resolve (PDB includes mozjs). feather_ui.pdb hardlinked as
  feather-ui.pdb in shell-new/target/release.
- probe-shadow/script/workers.html — feature-isolation pages staged for next era.
- evidence-extract.txt + evidence-levbat*.log — key capture sections.

### Open attribution questions (resume here)

1. NEXT ERA: run feature probes (shadow DOM / heavy-script / workers+structured-clone
   / noinject) interleaved with ctl+servo — erafire.py automates this on heat detection.
2. Detection-thread exe frames elusive: detection stack shows only verifier/ntdll —
   either timing race or detection runs on a system-context thread. Unresolved.
3. UST allocation traces never print in stop output even with FLG_USER_STACK_TRACE_DB —
   dead end confirmed.
4. The 280-byte allocation type unidentified — PDB record-size hunt doesn't map to
   object sizes; no static path found. Attribution hinges on feature discrimination.
5. Null-call AVs (c0000005 at rip=0) reproducible in validation-armed feather cold era,
   absent in servoshell and non-validation feather — validation-mode-only artifact or
   latent bug; deprioritized.

### mp containment track (shipped, verified)

- mp-default shipped (feather opt-out FEATHER_NO_MULTIPROCESS). Containment verified:
  0/200+ main-process corruption exits; content corruption real but reduced (~1/4 rate).
- Self-healing recovery shipped (servo@c0e71a7) + bounded spawn accept (servo@23d2dd3).
- Multi-tab kill verification: main survives, victim tab auto-replaced ~8s, others
  unaffected. Forwarding semantics: hub instance must NOT have FEATHER_NO_FORWARD.

### Registry state on the machine

- IFEO feather-ui.exe: GlobalFlag 0x02001000 (pageheap verifier + UST bit).
- IFEO svtest2.exe (validation-armed servoshell copy): validation on.
- ftest2.exe = renamed feather copy that escapes pageheap (control).

### Shard 3 (complete)

- 42,378 results, ~4h05m, valid report at pinned commit. Artifacts forwarded to linux
  lane + preserved at wltest/full-wpt-2026-12-05/shard-3-of-3/.

### Feather PR state

- feather#899 draft — dig diagnostics levers + crash capture extensions. HEAD e287544.
  Lever inventory in shell-new: NO_JIT NO_GLMEDIA NO_GLVIDEO NO_BYTECODECACHE
  NO_SCRIPTASYNC NO_INJECT NO_RESPAWN NO_TIMER1 NO_OFFTHREADION NO_MULTIPROCESS
  NO_FORWARD NO_HEAPDUMP MINIMAL LAYOUT1 OPAQUE PLAIN_PREFS GC_* etc.
