# Audit increment 339 — CPU contention suppresses the corruption era; victim content byte-identical

Date: 2026-12-06. Machine: Windows. Branch state: dig continuing on devin/heapdig-diagnostics (feather#899).

## Finding 1 — heavy CPU contention suppresses corruption ignition

While the WPT shard-3 measurement saturates the machine (12 parallel servoshell
processes, below-normal priority), corruption becomes un-ignitable:

- 8 cycles x 3 variants x 6s windows (ctl / mp / servoshell-copy interleaved,
  rapid create-destroy burst): all alive, zero capture growth.
- 6 cycles x 3 variants x 12s windows (generous load allowance): all alive,
  zero capture growth, zero validation stops.
- The identical burst pattern ignited genuine corruption within minutes in
  dead-cold eras when the machine was otherwise idle (inc-334/335).
- Validation-armed probes (feather github loads under pageheap verification)
  likewise produce zero stops in the same window — the validation-death mode
  shares the suppression.

Two candidate mechanisms, not yet discriminated:

1. **Race-window suppression**: heap corruption is a race that needs specific
   thread interleavings; extreme CPU saturation distorts scheduling so the
   window never opens. Counterintuitive but plausible — contention does not
   always amplify races; heavy oversubscription can serialize the offenders.
2. **Burst dilution**: under load, page load stretches out; the first-2s write
   burst that creates the victim+overflow overlap never temporally coincides.

Either way the operational consequence is the same: corruption measurement is
effectively blocked for the duration of a machine-saturating workload. The dig
watcher remains armed for natural era reheating.

## Finding 2 — victim block content is byte-identical across captures

The 280-byte victim blocks (verifier-stop 0xF, corrupted suffix pattern, per
inc-338) were fully captured twice; contents are byte-identical:

- 280 bytes, exactly 9 nonzero bytes.
- qword at offset 0x58 = 0x8000000000000000 (sign-bit pattern — as IEEE754 this
  is negative zero; as a tag this is the high bit).
- qword at offset 0x68 = 0xffffffffffffffff (all-ones — a canonical sentinel /
  NaN-space pattern).
- Everything else zero.

Interpretation: the victim is a freshly-initialized, highly stereotyped native
object. The two nonzero qwords resemble value-slot storage patterns (NaN-boxed
values: negative-zero as a double, all-ones as a sentinel/undefined-ish NaN
payload). This is consistent with — but does not prove — mozjs value storage
(object slots / elements backing store). A fixed stereotype of exactly 280
bytes (35 qwords) remains unexplained under that reading, since slot arrays are
variable-length; a fixed-size control structure embedding two value fields is
an alternative.

## Finding 3 — instrumentation upgrade armed

vdbg.py v3: when a verifier stop fires, the harness now snapshots every thread
of the debuggee and scans stacks for module-range return addresses — the
detection thread is captured while still inside the heap-free machinery. This
identifies WHO was freeing the victim (the object owner's sweep path) without
relying on user-mode exception dispatch, which verifier stops bypass. Armed
for the next hot era alongside the lever sweep (nojit / noglmedia /
simple-content discrimination).

## Discarded forensic avenue

The retained victim-region full-memory dump extract (from the natural-corruption
procdump captures) contains zero instances of the stereotyped victim pattern —
the extract is too small/empty to support dump-based victim hunting. Victim
attribution rests on the live-capture path.

## Era/contention scheduling consequence

Shard-3 runs for hours more. Dig measurement proceeds opportunistically:
watcher probes continuously; the moment validation stops return (hot era), the
lever sweep + thread-scan capture fire automatically. Write-side static audit
continues era-independently.
