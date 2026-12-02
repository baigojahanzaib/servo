# Increment 205 — keyboard input dig: keys reach feather forwarding, never fire in-page

## Status: PARTIAL — defect pinned to a region, dig incomplete (banked mid-flight)

## Evidence chain (empirical, display :0, FEATHER_DIAG=1)
- xdotool synthetic keys DO reach feather: `[diag] input key #N` fires per key —
  the winit KeyboardInput handler runs, so egui's wants_keyboard_input filter is
  not blocking and forwarding code executes (app.rs:2405+, incl. the explicit
  Space path that bypasses text-payload decoding).
- Neither character keys nor Space produce ANY in-page keydown — probe page with
  a document-level keydown listener + title echo never updates, with or without
  first clicking into the input element (window verified focused/active via
  xdotool getactivewindow).
- Mouse input DOES work end-to-end in the same harness (prior notification-prompt
  click verification), so notify_input_event plumbing per se is alive.
- servo's dispatch has no focus gate: handle_keyboard_event fires unconditionally
  at target_for_events_following_focus (document_event_handler.rs:1790+).

## Defect region
Between feather's notify_input_event call and the script-thread dispatch —
suspects in order: (1) constellation target_pipeline_id_for_input_event failing
for keyboard (warn "Unknown pipeline for input event. Ignoring." would be silent
in feather's stderr noise — NOT yet checked with a quiet filter); (2) webview
focus state — servo's docs say webviews start focused, but feather may never
re-assert focus after tab/window lifecycle events; (3) InputEventOutcome/
hit-test requirement regression in the input event id/ack flow.

## IMPORTANT harness notes discovered this dig
- pkill -f feather-ui KILLS THE CALLING SHELL (self-match on command line) — use
  pkill -x. Two probe runs were silently destroyed this way.
- krunner can steal focus on :0 — check getactivewindow, not just windowactivate.
- Window titles show "T:<title> — Feather" — the T: prefix is shell-side.
- Disk filled to 100% mid-dig (servo+shell-new targets = 77G) — compile checks
  and possibly the release build died to ENOSPC, not compile errors.

## Next step
grep feather stderr for the constellation warn with all noise filtered; if absent,
instrument webview.focused() state at input time. If input is confirmed dead for
real usage this is a P0 — no form typing anywhere — but note the audit never
verified in-content typing (harness-blocked historically), so severity on real
hardware is still open: xdotool XTEST may interact badly with winit in ways real
keyboards don't. A manual-or-alternative input path confirmation is needed before
declaring the defect user-facing.
