# Inc-221 — animated-image RAM fix: implementation design (successor entry doc)

This is the complete dig state for implementing the animated-image RAM fix
(root cause: inc-220). Everything needed to implement is here.

## Verified measurements (release build)
- Single 6 MiB GIF, 200 frames × 1024×768, on blank page: RSS 999 MB (+740 MB over
  257 MB blank baseline). Static PNG same dimensions: 309 MB (+52 MB).
  200 × 1024×768×4 B ≈ 600 MB decoded — matches full all-frame retention.
- Memory is stable, not growing: steady-state retention, not leak-churn.
- github.com: 21 animated GIFs, 1.1 GB anonymous RSS — substantially this class.
- Probe harness: `/tmp/wltest/giftest.html` + `biganim.gif` (200f) + `bigstatic.png`
  + `pngtest.html`; server on port 9421 (restart: `cd /tmp/wltest && python3 -m http.server 9421`).

## Architecture facts (verified by code reading — do not re-verify)

### Decode/retention side
- `RasterImage` lives in `components/pixels/lib.rs` (~line 340): `frames: Vec<ImageFrame>`,
  each frame a `byte_range` into ONE contiguous decoded pixel buffer. Multi-frame images
  decode ALL frames eagerly at load.
- Eviction machinery already exists and is correct: `evict_decoded()` drops the decoded
  buffer; `materialize_decoded()` re-decodes on demand from retained `encoded_bytes`.
  Drop-balanced global accounting via `ResidentBytes`/`GLOBAL_RESIDENT_DECODED_BYTES`.
  **BUT: `evict_decoded` returns 0 when `frames.len() != 1` — "Animated images are never
  evicted (v1)".**
- FEATHER_IMGMEM byte-eviction budget enforcement is ON by default
  (`enforce_resident_byte_budget` in components/net/image_cache.rs ~line 955).

### Upload/WR side — the crux
- `webrender_image_descriptor_and_data_for_frame` (pixels/lib.rs ~line 567):
  uploads `GenericSharedMemory::from_arc_vec(materialize_decoded())` — the ENTIRE
  all-frames buffer — as ONE WebRender image, once, at first use
  (`set_webrender_image_key`, components/net/image_cache.rs ~line 160).
- `GenericSharedMemory::from_arc_vec` (components/shared/net or shared crate ~line 96):
  **in-process mode SHARES the Arc zero-copy**; ipc mode copies into shared memory.
  In single-process (feather default), the WR copy IS the net copy — the same allocation.
  Net-side eviction therefore frees NOTHING while WR holds the image key.
- Frame advance (components/script/dom/document/animation_manager.rs ~line 340-380):
  sends `ImageUpdate::UpdateImageForAnimation` with the SAME image key and
  `descriptor.offset = frame.byte_range.start` — WR re-reads the same buffer at a new
  byte offset. **This offset trick is exactly why all frames must stay resident in WR.**
- Structural cache eviction can't help either: animating images are Arc-pinned
  (`Arc::strong_count > 1` — DOM node + animation state), and
  `enforce_completed_load_budget` skips pinned entries.

### Consequence
The bomb is fundamentally WR-side and design-level: the image key's all-frames buffer
lives as long as the key exists. No eviction-policy tweak fixes it — what gets uploaded
must change.

## Fix design: windowed re-upload (direction 1 from inc-220 — the correct fix)

Shape: bound WR-side retention to a window of frames around the playhead.

1. In the animation-advance path (animation_manager.rs), track the playhead position
   within the image's frames. When the playhead crosses a threshold beyond the currently
   uploaded window, re-upload the image data for the same key as a NEW buffer containing
   only frames `[lo, hi]` around the playhead (e.g. window of 10–20 frames), with byte
   ranges rebased to the new buffer layout; subsequent offset updates index into the
   rebased ranges.
2. Verify WebRender `update_image` semantics replace the old buffer in-place for the
   same key (check `paint_api.update_images` / `ImageUpdate::UpdateImageForAnimation`
   vs plain `update_image` — the existing update path already replaces descriptor+data
   semantics for animated images; extending it to carry new data should be small).
   If replacement drops the old buffer, RAM falls out naturally.
3. Loop wraparound: when the animation wraps to frame 0, re-upload the leading window.
   Frames decode sequentially, so re-decoding for window reconstruction is at most one
   full decode pass per loop — acceptable; in practice the decoded buffer is still
   net-side resident in the common case, making window construction a memcpy.
4. The net-side decoded buffer can then also be made evictable for animated images
   (remove the `frames.len() != 1` carve-out in `evict_decoded`) — after windowed upload,
   net-side bytes are only needed for window reconstruction, and re-decode is the
   correct fallback already implemented.
5. Static images are unaffected (single frame — window is the whole image).

Expected result: RAM per animated image ≈ window_size × frame_size instead of
frame_count × frame_size. Probe validation: giftest.html RSS should drop from ~999 MB
toward ~300–350 MB.

### Fallback (crude, only if windowed proves too hard)
Cap total decoded animation bytes at upload; oversized animations register frame 0
as static (never animate). User-visible freeze for giant GIFs — ship only behind a
pref, prefer the correct fix.

## Adjacent open questions (unverified, quick checks)
- Does pipeline/document teardown drop image keys + decoded memory? A navigation-away
  retention probe was attempted but inconclusive (xdotool key input did not reach the
  feather chrome address bar — window title never changed). Test with a working
  navigation method; if teardown does NOT reclaim, that is a second, independent
  retention defect.
- amazon 52% CPU residual presumed same class as github (inc-219): infinite animations.
  Confirm with the computed-style sweep probe when convenient (probe JS in inc-219/LANE_STATE).
- rIC hot-drain residual (inc-218): spec-allowed busy loop, flush-cadence relaxation
  16ms→50ms unmeasured against youtube hydration latency.

## Diagnostic tooling available
- `FEATHER_RENDER_DEBUG=1`: renderwhy rate-limited reason logging (incl. restyle-reason
  bits) + dldedup skip counting — merged on feather-engine.
- `FEATHER_IMGPROF=1`: IMGPROF upload logs (nframes per uploaded image).
- Branch `devin/dl-diff-instr`: byte-diff instrumentation for display-list dedup
  (debug-only, do not merge) — logs first-differing byte offsets/windows.
- `/tmp/wltest` probe pages incl. animloop/animkill/animhide/animstop timer probes.
