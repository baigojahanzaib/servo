# Audit increment 57 — visual verification unlocked in locked sessions; cluely below-fold defect closed (windows lane)

## Tooling breakthrough: PrintWindow capture harness

Visual verification was environmentally blocked since the console display
pipeline went to sleep (screenshots black, input doesn't wake it). Unlocked
permanently: Windows `PrintWindow(PW_RENDERFULLCONTENT)` captures a window's
contents in a locked session because rendering continues offscreen. Combined
harness (`work/vishot.py`): boot site → devtools-eval scroll → per-offset
captures — full visual verification with zero console-display dependence.
Bitmap note: capture bits are bottom-up, flip before saving.

## cluely.com below-fold blank — CLOSED (fixed)

The scoreboard's "hero perfect; below-fold blank (layer-2 raster)" verdict no
longer holds on tip. Captured evidence at scroll depths 2000/4500: below-fold
content renders — text sections crisp ("The easiest way to get beautiful,
shareable meeting notes", "12+ Languages", "300ms Response time", "95%
Transcription accuracy"), the app-mockup card with full transcript detail
renders completely. Layout measurement corroborates: 13 below-fold sections
with nonzero boxes and content. Attribution: the servo#309 restyle-on-finish
fix class (same family that closed defect-8) — the rasterization pipeline now
paints complex stacked content at depth.

Residual cataloged: at scroll depth 2000 a video/media element renders as a
solid black rectangle — consistent with the video-texture handoff bracket from
the defect-8 dig (decode/presenter healthy, pixels don't rasterize in complex
contexts). Not a regression — cosmetic, one element class.

## Symptom-index entries

- symptom: screenshots black / console input dead on windows VM → not a defect;
  the display pipeline sleeps. Use PrintWindow capture, never the console.
- symptom: PrintWindow capture upside down → bitmap bits are bottom-up; flip.
