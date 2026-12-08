# inc-345 — corruption detection lands on a glib/gstreamer worker thread; media exoneration complicated

2026-12-08, Windows dig lane.

## Fact

The freshest hot-era capture (feather-crash-capture.txt tail, 2026-12-08 ~03:35 UTC,
glvtest feather-ui.exe, pid 916, exception 0xc0000374 inside ntdll+0x103619 heap
machinery) carries a crashing-thread stack scan whose userland frames attribute to:

- gio-2.0-0.dll+0xa6a6e
- glib-2.0-0.dll+0xa8289
- libwinpthread-1.dll (the posix-thread shim gstreamer/glib use)
- avutil-57.dll / MFCORE.dll module load frames

and the process module list includes gstplay-1.0-0.dll, gstreamer-1.0-0.dll,
gstvideo-1.0-0.dll — a MEDIA-ACTIVE feather process, unlike the github-homepage
probe set on which the inc-344 structural exoneration was based.

## Interpretation (carefully bounded)

1. Detection site ≠ corruption origin. The thread that trips over heap corruption
   is whichever thread next performs a heap operation on the corrupted heap — often
   an innocent victim. Glib worker threads allocate constantly, so they are the
   statistically likeliest victim class in any process that has them.
2. HOWEVER: this capture proves media-active feather processes exist in the probe
   mix and DO corrupt. The inc-344 exoneration only covered probes that never load
   the gst stack. If corruption required github-class content AND github never loads
   media, this capture should not exist — yet it does. Possibilities:
   a. github.com sometimes serves media-exercising content (video thumbnails, ads,
      or login-state differences) — the exoneration sample was era-limited.
   b. the corrupting probes are not the pure-homepage probes but mp/multi-tab or
      other media-exercising variants whose deaths were capture-attributed loosely.
   c. media is not required but sometimes present — the exoneration holds for the
      homepage path while this capture is a different probe class.
3. The 280-byte overflowing allocation family remains unidentified. If the writer
   is media-adjacent, 280-byte structs exist throughout gst/glib — but the victim
   object's byte-pattern (mostly zeros + 2 sentinel qwords) is equally consistent
   with many freshly-initialized C structs. The mozjs value-slot hypothesis is NOT
   strengthened or weakened by this capture.

## Consequence for the dig

- Media is back on the suspect board at reduced-but-nonzero weight. The clean
  discriminating experiment for the next hot era: capture the mod list of every
  corrupting ctl probe (single-process, github) — if corrupting ctl probes NEVER
  have gst loaded while this capture did, the capture is a different probe class
  and the exoneration survives narrow; if corrupting ctl probes DO sometimes load
  gst, the exoneration was sample bias.
- erafire's vdbg probe output already records mod lists per probe — analysis is
  a grep away once deaths recur.

## Secondary observations

- The hot era of 2026-12-08 03:24-03:35 UTC was ~11 minutes, shorter than the
  historical ~45min windows. Ignition had been manually restarted minutes before;
  window length variance remains unexplained.
- Harness interference note (process-level): concurrent batteries using
  `taskkill /IM feather-ui.exe /F` mutually kill each other's probes — any future
  multi-harness measurement must serialize or use PID-targeted kills.
