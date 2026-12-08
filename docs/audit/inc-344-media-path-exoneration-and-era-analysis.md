# inc-344 — probe-path media exoneration proof; cold-era analysis; validation-batch state

## Probe-path media exoneration (decisive, cheap)

vdbg DLL-load capture on a github.com probe (2026-12-08): of 152 DLLs loaded by
the feather content process, ZERO are gstreamer/glib — the media stack never
initializes on github.com homepage loads (no playback starts, libs stay
unloaded). Consequences:

1. The soup-3.0-0.dll entry-point dialog noise observed post-restart is
   irrelevant to the corruption surface — it only fires on pages that actually
   initialize media, which github probes never do.
2. Media exoneration no longer rests on the noglmedia lever alone: the media
   pipeline is structurally absent from the probe workload. The corruption
   surface is non-media by construction, not just by lever.
3. Therefore the 6+ hour cold era CANNOT be explained by the post-restart
   DLL-environment degradation — probe content fidelity is unaffected.
   Cold-era causes remaining: CPU contention (builds saturated the machine for
   much of the window — established suppressor per inc-339) and stochasticity.
   Truly contention-free ignition time in the window was only ~1h.

## Runtime-environment notes (post-restart)

- The system has TWO gstreamer runtimes: gstx (build-time, lacks soup entirely,
  glib 2.74) and Program Files (glib 2.80.5, has soup-3.0). glvtest/fb1076 probe
  dirs now carry the full aligned Program Files 2.80.5 dll set — harmless either
  way since probes never load them.
- igbat/erafire probe env now prepends gstx bin to PATH (memory-documented
  requirement for servo test binaries).

## Validation-batch state (2026-12-08 03:00 UTC)

- servo#1076: compile+unit+render-smoke green; incidence battery armed in
  erafire (ctl/after1076 interleave) awaiting era heat.
- memory cluster #1072/#1073/#1074/#1077/#1078/#1079/#1080: all validated and
  marked ready; #1073 rebased post-conflict and re-validated. One as-authored
  compile defect found+fixed on #1072 (missing CustomTraceable import).
- fleet-debt repairs merged en route: feather#929 (main compile break —
  braces dropped in #912 merge), servo#1092 (stale test rename).
