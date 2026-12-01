# sec-win37 — gst seek failures must not error the media element

## Symptom
cnn.com hero clips die with MEDIA_ERR_DECODE (element error code 3) frozen at
currentTime 0, while sibling clips in the same page play fine. Windows lane,
release tip post-#274/#287.

## Root cause
gst-play reports seek failures — typically player JS firing its init/loop seek
before the pipeline has prerolled — through the same `error` signal as fatal
pipeline errors. Servo's handler surfaced every one as `PlayerEvent::Error`,
which htmlmediaelement turns into the media-data-processing fatal steps
(MEDIA_ERR_DECODE, element dead). Nothing in the media element model allows a
failed `currentTime` set to error the element; chrome/firefox keep playing.

## Evidence (measured, cnn.com live, devtools eval)
Pre-fix: 3 videos `err:3` stuck at ct 0; exactly 3 backend `Failed to seek`
log lines — 1:1 correlation. Post-fix: 0 videos errored, 4 seek failures all
swallowed, clips advancing (ct 0.01→5.52 etc.).

## Fix
`connect_error` handler in the gstreamer player backend swallows errors whose
message starts with "Failed to seek" (gst-play's stable phrasing) with an
eprintln evidence line; everything else propagates as before.

## Symptom index entries
- symptom: video element err=3 (MEDIA_ERR_DECODE) frozen at ct 0, page otherwise fine
  suspect: gst seek failure surfaced as fatal — FIXED cd552cd6823 (non-seek
  backend errors still propagate; if seen post-fix, look at real decode)
- negative: pre-preroll seek failure is NOT a pipeline death sentence and NOT
  a codec defect — it is a no-op the backend reports noisily.
