# inc-329 — teardown-race source audit of components/script (read-only)

Coordinated complement to the ownership hunt (banked360 chain). Read-only audit of pipeline
teardown ordering: what can touch freed script memory after ExitPipeline.

## Teardown sequence (handle_exit_pipeline_msg, script_thread.rs)

1. documents.borrow_mut().remove(pipeline_id) — document detached from collection FIRST.
2. parser.abort(cx, AbortReason::PipelineExited) — stops parser consuming network.
3. document.clean_up_media_elements — fleet-added (sec-win22): spec unload steps do NOT run on
   pipeline exit, so players are stopped explicitly here.
4. layout exit_now; animations cleared; browsing context discarded; image cache cleared.
5. global scope tear_down(): fetch group terminated, event sources closed, module map dropped,
   worker fonts freed.
6. clear_js_runtime: geolocation stopped, workers infra removed, WindowState::Zombie,
   task manager cancels all tasks and ignores future tasks; js_runtime reference dropped.
7. task_queue.remove_tasks_for_exiting_pipeline — queued tasks for the dead pipeline dropped.
8. PipelineExited sent to constellation; paint_api.pipeline_exited.
9. LivePromiseReferences::expensive_prune_dropped_promises; purge_arenas.

## Concrete candidates

### C1 — documentless-pipeline teardown skip (STRONGEST)
`if let Some(document)` wraps the entire teardown body. A pipeline in incomplete_loads (document
not yet committed — early in load, exactly what dominates the respawn loop) has NO document: parser
never aborted, networking never terminated, media/layout/globalscope teardown all skipped. Only
task-queue removal and channel teardown apply. Network completions and stream machinery for the
pipeline continue with no living owner — any state those paths mutate after this point is
posthumous. The respawn loop recreates pipelines within ~8s, so orphaned incomplete-load machinery
overlaps the replacement pipeline's lifetime continuously.

### C2 — cross-runtime GC broadcast on every close
handle_close_top_level_browsing_context sends TriggerGarbageCollection to EVERY script event loop
on every webview close. In the respawn loop this is continuous forced GC pressure across all
runtimes — including runtimes whose pipelines are mid-teardown. GC tracing runs concurrent with
pipeline destruction as a matter of design here. mozjs GC-incremental lever exonerated GC *timing*
wholesale, but that lever does not change finalization/rooting correctness, only pacing.

### C3 — task removal is queue-only, not in-flight
remove_tasks_for_exiting_pipeline drops QUEUED tasks. Tasks already dequeued and executing, or
blocked in network/stream reads, complete normally. Rust ownership makes most such completion
benign — but any such task that mutates shared native state (GL surface associations, font cache,
image cache now shared/cleared) acts on generation-stale assumptions. The image cache is cleared
eagerly at teardown (servo/servo#45239 reference) while in-flight decodes may still reference it.

### C4 — promise pruning is best-effort, periodic
LivePromiseReferences::expensive_prune_dropped_promises runs at exit — promises capturing pipeline
state whose referents died are pruned here, but a promise task already scheduled on ANOTHER
pipeline's queue (cross-pipeline references via window.open / aux webviews) can still fire later
touching dead pipeline state. aux/adopted webviews make cross-pipeline object graphs routine.

### C5 — media thread is process-global
The player stop path is explicit, but gstreamer/glplayer machinery lives in a process-global media
thread. clean_up_media_elements depends on every element being reachable at teardown; elements in
GC limbo (unreachable but not yet finalized) miss cleanup until finalization — which may happen
post-exit during the TriggerGarbageCollection sweep of C2, i.e. player teardown interleaves with
the very GC the close broadcast triggered.

## Non-candidates (checked, benign)
- Dead channels with live senders: rust channel send failure is benign by construction.
- Servo embedding of off-thread compile is reference-counted and mozjs joins its own helper threads
  at runtime destruction — ordering enforced inside mozjs for the runtime-local threads.

## Discriminating value
C1 predicts: corruption rate scales with the fraction of deaths occurring DURING load (incomplete),
not after commit. The respawn-loop deaths are exactly load-phase deaths (about:blank loads are
instant, so blank respawns are committed; github respawns die mid-load — matching the observation
that github drives corruption far harder than blank). FEATHER_NO_RESPAWN battery results will
discriminate the churn dependence wholesale; if implicated, C1 is the first audit target for a
mechanism-level fix (abort incomplete loads at pipeline exit before document check).
