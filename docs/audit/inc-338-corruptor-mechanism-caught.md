# Audit increment 338 — corruptor mechanism caught: linear heap-buffer-overflow of a 0x118-byte allocation

## The breakthrough

After the blank-burst verdict proved corruption is content/script-driven, the
heap-validation "artifact" verdict was re-examined and found wrong: blank
survives validation indefinitely, github dies 100% deterministically at 8-9s,
servoshell survives github under identical validation (3/3). The validation
deaths are the verifier catching real feather-specific content-driven heap
misuse early — not an artifact.

A ctypes debug-output capture harness (work/vdbg.py — verifier stops print
full diagnostics to the debug output only when a debugger is attached, which
is why procdump/WER/in-process capture all missed them) captured the stop:

```
VERIFIER STOP 000000000000000F: corrupted suffix pattern
    <heap> : Heap handle
    <addr> : Heap block
    0000000000000118 : Block size
    <addr> : corruption address
```

**Stop 0xF = corrupted suffix pattern: a write past the end of a heap
allocation. Five of five captured stops show identical shape: block size
exactly 0x118 (280 bytes), corruption address exactly one-past-end
(block+0x118).** This is a linear heap-buffer-overflow of one specific
allocation size class — not wild-pointer scatter, not use-after-free.

## What this rules in/out

- OUT: random-memory wild writes, UAF-type corruption as primary mechanism.
- IN: a memcpy/write whose length exceeds a 280-byte allocation — struct-size
  ABI mismatch, missing length clamp, or off-by-N fixed copy.
- The consistency (5/5 identical size) means ONE allocation type is the victim
  — or one write site with a fixed wrong length.

## Why servoshell survives validation while feather dies

Open question. Either feather's embedding activates a write path servoshell
never hits, or the same overflow exists in both but servoshell's heap layout
hides it in slack. The write is content-driven in both interpretations.

## Instrumentation chain that failed, for the record

procdump (no first-chance dump on verifier breakpoints), WER LocalDumps
(verifier terminates bypassing unhandled-exception path), in-process vectored
capture (verifier stops bypass user-mode exception dispatch entirely when no
debugger is attached — the int3 only exists when a debugger is present).
What works: ctypes debuggee capturing OutputDebugString text.

## Next

Victim-block memory content capture in progress (object identification from
block bytes). Full-guard-page write-time capture attempted — guard pages did
not engage even at PageHeapFlags=3 (victim heap may be a private/CRT heap or
the allocation path escapes pageheap coverage).
