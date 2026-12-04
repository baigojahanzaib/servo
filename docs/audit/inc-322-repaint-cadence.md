# inc-322: repaint cadence attribution

## Question

Real-hardware YouTube felt laggy. Before changing media or compositor code,
pin whether the shell is self-sustaining a high-rate repaint loop independent
of actual page damage.

## Method

Release build, `DISPLAY=:99`, `FEATHER_FRAMES=1` and `FEATHER_PRESENT_PROF=1`.
The profile must contain `prefs.txt` with `onboarded=2` and `splash=0`;
otherwise the first-run experience itself is part of the measurement.

## Artifact pinned: clean profiles measure onboarding

A completely clean profile continuously repaints because onboarding is active.
`repaint_causes` repeatedly named:

- `src/ui/setup.rs:1045`
- `src/ui/onboarding.rs:132`

That run produced roughly 90 shell frames/s. This is not evidence of a browser
playback defect: those two paths intentionally request animation frames while
first-run setup is visible. Performance validations must use a completed
profile.

## Completed-profile measurements

Direct progressive 1080p H264 control, onboarded profile:

- frame interval averaged 27.3-28.2ms across steady buckets;
- `newframes` advanced approximately one per shell redraw (111/120,
  231/240, 351/360, 471/480 cumulative counters);
- servo composite count nearly matched redraw count (about 144-150 per
  150 redraws);
- `egui-run` and `egui-paint+blit` were locally sub-millisecond steady-state,
  while `swap-present` averaged about 3.3ms.

ok.ru video, onboarded profile:

- initial document loading did request continuous repaints from the tab strip,
  toolbar progress indicator, and browser tick;
- after loading those repaint causes cleared;
- cadence was approximately 30 shell frames/s over the 20s run, not the
  approximately 90fps onboarding artifact.

## Verdict

No persistent post-onboarding shell self-repaint storm is reproduced at
current tip. The loading progress animation intentionally repaints while the
document is loading, and video damage drives steady-state redraws. The earlier
approximately 90fps measurement was a first-run-profile artifact.

This does not prove the real-hardware YouTube lag is fixed; it only removes a
plausible shell-side mechanism locally. Hardware validation should compare
`presentprof` and `ui_stall` metrics from a completed profile against the
original build7/hotfixC session.
