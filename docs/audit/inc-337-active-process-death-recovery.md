# Audit increment 337 — active process-death recovery

2026-12-05 22:40 UTC. Author: windows child session (heap-corruption dig).

## Defect

Multiprocess containment isolated crashes but recovery was passive: when a
content process died, the constellation learned of it only through the
lifeline channel closing (reaping) or a later send-error. The panic-recovery
machinery (crash-page replacement pipeline) fired only on the send-error
path — which requires the constellation to attempt a send to the dead
pipeline. An idle dead tab therefore sat silent indefinitely; verified live
(banked393): kill content process → main survives, nothing recovers in 10s+.

## Fix (servo@c0e71a7)

- `ProcessManager` entries now carry `Option<ScriptEventLoopId>` — the event
  loop a script content process was hosting is recorded at spawn
  (`add_script_event_loop`).
- `remove()` returns that id; the constellation's `RemoveProcess` handler
  routes it into the existing `handle_panic`, which rebuilds each affected
  webview with the crash-page pipeline and closes the stranded pipelines.
- No new recovery machinery — reuse of the panic path guarantees the embedder
  notification (`notify_crashed`), crash-page sandboxing, and Reload-button
  semantics are identical to in-process panics.

## Verification

Live on Windows: launch mp feather on github.com, kill the content process —
main process alive throughout and the content-process count is restored to 1
within 3 seconds (automatic replacement spawn, zero interaction). Burst
harness refired on the recovery-enabled binary; watching for recovery-loop
pathology under corruption pressure (content corruption does occur in mp
mode — containment events exercise this path for real).

## Interaction with the corruption dig

This changes the cost model of corruption under mp: a corrupting content
process now costs a visible crash-page + reload instead of a silent dead tab
or a lost browser. It does not affect corruption incidence (root cause open)
nor single-process mode, where corruption remains fatal to the browser —
mp-default remains the load-bearing mitigation.
