# inc-301 — heap corruption: victim threads identified as style-system workers

## Status: OPEN — victim identified, corruptor still at large

Follows inc-300. The extended crash capture (exception params + full registers,
feather#841) plus a corrected symbolization pipeline produced the first victim-side
identification.

## Symbolization pipeline correction

llvm-symbolizer resolves nothing when fed raw captured virtual addresses — the PDB
is indexed by LINK-TIME addresses. Correct input: `0x140000000 + (captured_va - exebase)`.
With this, the victim thread frames resolve.

## Victim identification

The detecting/victim threads are style-system workers mid-cascade:

- `style::properties::PropertyDeclaration::parse_into` — CSS parsing
- `thin_vec::ThinVec<PropertyDeclaration>::reserve` — declaration vector growth
- `heapsort` over `PropertyDeclarationBlock::update` — cascade sorting
- `wgpu_hal::dx12::Device::create_pipeline_layout` — native compositor operation interleaved

Registers at death: rbx/r15 = page-aligned heap-segment bases (native heap), fault =
read of null+0x24 inside ntdll heap machinery.

## Critical constraint chain

1. Rust allocations use jemalloc — rust vector growth never touches the windows system heap.
2. The corruption IS in the windows system heap (0xc0000374).
3. Victim threads are style workers — but the corrupted memory must be native (C/C++)
   allocations: wgpu/d3d12, gst/glib, mozjs, or system internals.
4. Corruption requires media-pipeline construction × heavy concurrent load, in the
   construction/early-operation window (no teardown ever occurs).

## Reframed theory

Media construction itself is not necessarily the corruptor of media memory — it may be
the corruptor of SHARED native heap or simply the thread-churn catalyst that aligns a
process-wide concurrency race. The style-system victim pattern plus the media requirement
points at native allocations both subsystems share: wgpu/d3d12 compositor memory (both
media frames and CSS-composited content flow through it) is now the prime shared suspect.

Caution: raw stack scans include stale qwords; the CSS frames are mutually coherent
(parse + reserve + sort) so confidence is moderate-high, but the wgpu frame may be residue.

## Next

Harvest more extended captures (battery passive) and look for repetition of the victim
pattern; audit wgpu/d3d12 native allocation paths for thread-safety assumptions.
