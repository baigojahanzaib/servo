# Audit increment 342 — victim-type candidate analysis: sizeof-280 PDB hunt

Date: 2026-12-07 ~22:00 UTC. Static attribution work during cold era.

## Method

The victim allocation is exactly 280 bytes (0x118). Extracted every struct/class of
sizeof exactly 280 from the mozjs PDB type stream (pdbtypes.txt): 26 unique types.

## Elimination logic

Victim bytes (identical across 4+ captures): zeros everywhere except
qword@0x58 = 0x8000000000000000, qword@0x68 = 0xFFFFFFFFFFFFFFFF.
Capture happens at free-time, post-destructor.

- All mozilla::Vector types REJECTED: mBegin@0 always non-null post-construction
  (points into inline storage), victim bytes 0..0x57 are all-zero.
- All vtable classes REJECTED (vtable ptr@0 nonzero): includes js::jit::MWasmCallCatchable.
- JS::RealmStats REJECTED semantically: u64 counter fields, sentinels meaningless,
  and it's measurement-only allocation, not content-load churn.
- icu calendar/units types: implausible content-load alloc churn.

## Prime suspect family

`v8::internal::regexp::BacktrackStack` — sizeof exactly 280. Irregexp (v8-derived)
C++ in mozjs: heavy pointer arithmetic, per-regexp-execution allocation churn,
exactly the github-class-vs-wikipedia discriminator (app content runs orders of
magnitude more regexp compile/exec: validation, parsing, highlighting).
Unverified: constructor init state (data_ pointer at offset 0 may be non-null
post-construction — source unavailable locally, prebuilt mozjs). Even if this
specific type fails layout matching, the regexp engine family is the strongest
candidate domain: it is C++ NT-heap allocation territory with dense linear
memory access — matching the corruption signature.

## Action taken

erafire battery gap closed: added probe-regexp.html (regexp compile+exec churn,
alternation/backtracking pressure, unicode/flag variants) — discrimination probe
missing from the original shadow/script/workers set. erafire restarted with the
7-way battery.

## Corroborating observations

- NT-heap victim (not jemalloc): points at C/C++ code — mozjs irregexp is the
  largest C++ allocation-churn surface in content load once media-GL is exonerated.
- Overflow is small (suffix-zone only, victim at page-end): consistent with a
  fixed-record or small linear overwrite — e.g. backtrack frame push past a
  capacity boundary.
