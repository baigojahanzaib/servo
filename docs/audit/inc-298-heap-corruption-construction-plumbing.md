# inc-298 — heap-corruption elimination cascade: construction-era plumbing isolated

## Status: OPEN — isolated to media pipeline construction/teardown machinery

Follows inc-297. Three controlled bisect layers executed against the github.com homepage
cold-boot heap-corruption reproduction (0xc0000374, ~25-40% death rate in death-active eras):

| configuration | deaths | verdict |
|---|---|---|
| media dlls present (control) | 2/8, 3/6, 2/6 across eras | baseline ~30% |
| all media dlls removed | 0/8 + 0/8 (two eras) | media pipeline REQUIRED |
| FEATHER_NO_GLVIDEO=1 (gl sink off) | 3/8 | GL video path EXONERATED |
| decode dlls removed (libav/dav1d/gstlibav) | 3/8 | decode EXONERATED |

The decode-off result is the sharp one: in those runs gstreamer logs plugin-load errors,
pipelines never reach data flow (zero [mse] CREATE/push lines), yet corruption still
reproduces at the baseline rate. Media element creation + presenter spawn + pipeline
construction attempt is sufficient — no frame decode, no GL sink, no media data flow needed.

## Surviving suspect set (narrowed)

1. servomse element construction/destruction itself — glib-subclassed rust element,
   appsrc+ghostpad creation, glib object lifetime across the FFI
2. pipeline construction/teardown machinery in player.rs — playbin/decodebin setup,
   bus handlers, the injection sync handler
3. gst/glib core usage patterns — refcounting across threads at element/bin teardown
4. presenter spawn machinery (media_thread/glplayer registration)

Exonerated: GL video sink path (glvideo-off same rate), libav/dav1d decode, frame upload/
CPU extraction, epaint texture machinery, mozjs rooting, profile state, the crash-filter
artifact class. Deaths hit at reproducible early-load phases (307/516/834/1284 line counts)
because corruption detection is allocation-phase-deterministic.

## Contemporaneous fix: vello panic class closed

The elimination cascade was nearly blocked by a NEW deterministic crash: vello_cpu
"attempted to rasterize before flushing" panic at full-load in 16/16 rounds. Root cause:
shell-new/Cargo.toml placed the vendored epaint patch (the existing flush fixes) inside
[patch."https://github.com/servo/stylo"] instead of [patch.crates-io] — the patch never
applied in ANY build; the panic was live since epaint glyph rasterization moved to vello.
Fixed + verified in feather#827 (7/8 full-load survival post-fix, sole death = this heap
corruption). accesskit_macos patch had the same silent-never-applied misplacement.

## Repro assets

- payloads: work/glvtest (full media, FEATHER_NO_GLVIDEO lever), work/nodecode (decode dlls
  hidden/), work/nomedia (all gst/glib dlls hidden), work/diagprobe (older-gen binary)
- harnesses: work/ghctl.sh / ghnoglv.sh / ghnod.sh / ghcollect.sh — 8-round cold-boot
  batteries, 50s windows, death = process gone + 0xc0000374 capture in
  work/feather-crash-capture.txt
- capture analysis: work/heapanalyze.py / heapsym2.py + exact-gen PDB per payload
