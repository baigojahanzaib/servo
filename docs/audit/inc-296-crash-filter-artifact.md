# inc-296 — github.com racy crash CLOSED: self-inflicted by the crash-capture filter

## Resolution

The github.com racy silent-crash class is **closed**: it was an artifact of feather's own
crash-capture filter (`shell-new/src/crashdump.rs`, added feather#114 on 2026-11-25), not a
content/engine defect. Fixed in feather#825.

## Mechanism (fully verified)

1. The filter registers as a vectored exception handler → fires on EVERY exception in the
   process, including benign first-chance SEH control flow that ntdll/mozjs/gstreamer use
   internally and handle normally.
2. It scans 512 qwords upward from the faulting thread's rsp with no upper-bound check.
3. When rsp is within 4KB of the committed stack top, the scan reads off the end of the
   mapped region and faults INSIDE the filter — a nested exception that is instantly fatal.
4. The forensic "scan loop crash" at feather-ui.exe+0x6ed2a0 (inc-295) was this loop:
   the 512 bound, the `v >> 36 == 0x7ff` range test, the writeln formatting all match exactly.
   The mozjs `RootedTraceableSet` attribution in inc-295 was a red herring caused by slight
   PDB/generation misalignment; the exact-generation symbolization never confirmed it.

Why racy / early-load / github-specific: first-chance exception rates and thread stack depths
vary with content; github's early CSS/JS phase has heavy exception traffic on deep worker
threads. ebay boots threw fewer or differently-timed exceptions. Any debugger attachment
changes first-chance dispatch ordering — the observed heisenbug.

Collateral damage assessment: the filter existed in every build since 2026-11-25. It both
caused process deaths AND poisoned crash statistics — the capture file is ~90% noise
(first-chance 0x6ba / 0xe06d7363) and the single capture slot was usually wasted on noise,
so real crashes were hidden. Some fraction of historical "cold-boot variance" surveillance
blanks were likely filter-induced deaths.

## Fix (feather#825)

- Scan clamped to the thread's real stack bounds via NT_TIB StackBase.
- Capture restricted to fatal codes only: 0xc0000005, 0xc0000374, 0xc0000409, 0xc000001d,
  0xc00000fd.

## Verification

- Instrumented build, github.com cold-boot battery: deaths 2/5-ish baseline → 1/6 post-fix,
  and the single remaining death was a DIFFERENT failure mode (UI-thread stall at 1277 log
  lines — separate defect).
- The fix immediately paid off: a real STATUS_HEAP_CORRUPTION (0xc0000374) event was captured
  cleanly for the first time with symbolizable in-exe frames. Preliminary symbols point at
  epaint texture-delta operations on the crashing thread's stack — a genuine latent heap
  corruption defect, now actionable. That is the NEXT dig.

## Follow-ups

- Heap-corruption dig: capture exists in work/feather-crash-capture.txt (tail events);
  exact-generation PDB in shell-new/target/release.
- The vendored+instrumented mozjs (rooted-traceable leak detection) remains a local uncommitted
  diagnostic — produced zero signals, consistent with the filter-artifact root cause.
- Historical crash-classification audits citing racy silent crashes should be re-read with
  the filter artifact in mind.
