# inc-300 — heap corruption: teardown theory closed by lifecycle instrumentation

## Status: OPEN — corruption isolated to construction/early-operation machinery

Follows inc-298/299. The lifecycle-instrumented build (branch devin/media-lifecycle-instrumentation,
commit 16be5c33f46) adds CONSTRUCT/DISPOSE/FINALIZE-DROP logging with thread ids and instance
pointers to both servo source elements.

## Critical correction

**servomse never engages on github.com.** github homepage videos are progressive mp4 fed through
ServoSrc (source.rs), not MSE. The earlier MSE-focused audit steps and the isolated MSE
experiment batteries were orthogonal to the actual corruption path — their clean results were
expected, not informative. The media evidence chain stands (media dlls required) but the
element in play is ServoSrc.

## Instrumented battery results

8/8 deaths on github homepage in the instrumented era (death rate varies by era; all eight
produced heap-corruption captures). Key finding: **zero DISPOSE/FINALIZE events in every run,
died or survived.** ServoSrc elements are never destroyed during reproduction windows — the
teardown-UAF theory is dead. Corruption lives in construction or early-operation machinery.

Construction facts: two ServoSrc instances per github load, constructed on DIFFERENT worker
threads (ThreadIds in the 59-68 range — concurrent construction). Deaths can strike within
~10 log lines of pipeline construction + preroll state transitions (ct5: death at line 55,
construction at line 44).

## Surviving suspect zone

Pipeline construction + early operation under concurrent load: appsrc creation inside
ServoSrc, decodebin dynamic-pad discovery, caps negotiation, gst streaming-thread startup —
running concurrently across two video elements plus github-scale allocation churn.
Destruction, decode content, GL sink, data flow all exonerated by the prior matrix.

## Next-phase instruments (ranked)

1. Victim-object identification — enhanced capture writing heap-region memory at corruption
   detection (the corrupted block's vtable/signature names the subsystem). Full-memory dumps
   infeasible on this VM (disk); needs targeted heap-segment capture.
2. Thread-role analysis — identify what threads 59-68 are (media construction workers?) and
   whether construction concurrency is itself the race participant.
3. gst-side native tracing (GST_TRACERS/GST_DEBUG) in a reproduction run for the C-side view.
