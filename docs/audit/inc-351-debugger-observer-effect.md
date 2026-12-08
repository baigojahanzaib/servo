# inc-351 — observer effect: debugger-attached probes do not corrupt

2026-12-08, Windows dig lane.

## Fact

During the 2026-12-08 ~05:17-05:25 UTC heat wave, plain ctl probes (glvtest feather,
github.com, single-process) died of heap corruption at rate 20/20 within 7.8-12s.
Simultaneously, erafire's vdbg-instrumented ctl probes — same binary, same content,
same era, ctypes debugger attached — accumulated 5.4MB of probe output across many
cycles with **zero** corruption markers and zero verifier stops.

## Interpretation

Debugger attachment suppresses the corruption race. The corruption is a
timing-sensitive concurrency violation (consistent with the final attribution:
invalid deferred framebuffer blits racing context teardown/resize). A debugger
serializes exception dispatch and dilates thread scheduling enough that the race
window never aligns. This is why the upgraded forensic capture chain (victim-block
bytes, 8-byte overflow payload, PREMEM neighbor capture, allocation-stack threadscan)
never fired on a live stop despite being correctly armed: the instrumented probe
cannot catch the crime because instrumentation prevents it.

## Methodology consequences

1. Incidence measurement must use UNINSTRUMENTED probes (exit-code observation);
   the battery1076 harness (plain Popen + CORRUPT_RCS exit codes) is the correct
   instrument.
2. Write-time capture of the overflow would require a non-invasive observer —
   the candidates never tried: ETW heap tracing, or hardware watchpoints set
   out-of-process without breakpoints. Now academic: with #1076 validated as the
   culprit fix, the victim-object identity is a confirmation detail rather than
   a prerequisite.
3. Any future corruption-class dig in this codebase should expect the same effect
   and design for exit-code epidemiology first, forensics second.
