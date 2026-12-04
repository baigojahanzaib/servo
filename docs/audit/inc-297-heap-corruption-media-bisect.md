# inc-297 — heap-corruption dig: bisected to the media pipeline

## Status: OPEN — isolated, not yet root-caused

The residual github.com killer after the crashdump-filter artifact closure (inc-296) is a
real **heap corruption** defect (`STATUS_HEAP_CORRUPTION` 0xc0000374, detected inside ntdll
heap validation). With the fixed capture filter every occurrence now self-captures cleanly.

## Established facts

- Reproduction: github.com homepage cold-boot battery dies at ~35-50% rate post-filter-fix,
  always with the same 0xc0000374 signature at the same ntdll detection address. Deaths happen
  during early load (heavy CSS/JS parse phase, ~300-800 log lines).
- github.com subpages (repo/trending), guardian, ebay: 0 deaths across dozens of rounds.
- **Bisect decisive**: same binary, same site, same harness with all gstreamer/glib/ffmpeg
  dlls removed → **0/8 deaths** (vs ~40% with media). The corruption originates in or through
  the gstreamer/GLib media pipeline. The nomedia browser boots and loads github fine (probes
  fail gracefully — media degradation is graceful by design).
- Corruption is in the **Windows system heap** — rust/jemalloc allocations are not involved;
  the corrupted memory belongs to C/C++-side allocations (gstreamer/GLib itself, ANGLE, or
  system components used by the media path).
- In-process capture: work/feather-crash-capture.txt; 15 heap-corruption events on file.
  Recurring in-exe stack frames across independent captures implicate destruction-time paths
  (drop glue, thread-exit TLS destruction) — consistent with use-after-free/double-free shape,
  though raw stack scans are low-confidence individually.

## Eliminated in audit

- epaint texture machinery: pure safe rust, vendored but zero unsafe — cannot corrupt the
  C heap; its frames in captures are noise/victims.
- MSE buffer push path: `Buffer::from_slice(data.to_vec())` copies — lifetime-safe.
- CPU frame upload path (render.rs pack_plane): slice-safe rust throughout.
- mozjs rooting leak theories: instrumented vendored mozjs produced zero REMOVE-MISS /
  THREAD-EXIT-LEAK signals across multiple crash reproductions.

## Live suspect areas (ranked)

1. **The fleet-written in-band injection machinery in mse_source.rs** — flush events,
   synthesized stream-start/caps/segment injection, pad gymnastics. Highly unconventional
   gstreamer usage; upstream elements are not stress-tested against these patterns. Prime
   suspect if corruption is in gstreamer internals triggered by edge-case usage.
2. **GLib object lifetime across the rust FFI boundary** — glib-rs wrappers are safe for
   normal use, but the fleet's aggressive patterns (objects cloned and pushed across threads
   while pipelines are torn down) stress refcount/threading assumptions.
3. **servo↔gstreamer appsrc/decodebin3 lifecycle** — pipelines constructed and destroyed
   rapidly during early load; teardown races in decodebin3 dynamic-pad handling are a known
   upstream fragility class.
4. Audio/video sink paths (audio_sink.rs, render.rs GL machinery) — less audited.

## Notable convergence

Both open hardware/media defects now live in the same subsystem boundary: the build7
hardware GL crash (zero-copy import lifetime — awaiting hardware verdict) and this heap
corruption both center on media-surface/buffer lifetime management. A unified hardening or
eventual process-isolation of the media pipeline would address both classes. "Crashes must
never kill the app" ultimately argues for media running out-of-process regardless of these
individual fixes.

## Repro assets

- Battery harnesses: work/ghcollect.sh (multi-site rotation), work/ghnomedia.sh (nomedia
  control), work/diagprobe (media payload), work/nomedia (dlls in hidden/ subdir)
- Captures: work/feather-crash-capture.txt (in-process, exact-generation frames)
- Exact-gen PDB: shell-new/target/release/feather_ui.pdb
- Bisect instructions: media-off = move gst*/glib/av* dlls out of payload; confirmed the
  browser degrades gracefully.
