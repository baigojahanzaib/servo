# inc-328 — heap corruption: integration narrowing, respawn-loop discovery, session confound

Status of the dig as of 2026-12-05. Continues inc-327 (native narrowing) and inc-303 (victim
identification).

## Verdict chain this round

1. **servoshell (upstream, same engine core) is clean on about:blank**: 6/6 interleaved rounds no
   death, zero WER dumps; 60s under procdump first-chance exception monitoring: zero corruption
   exceptions (only benign 406D1388 thread-naming). Bare lifetime 45s+ confirmed. Both single-process
   (feather multiprocess is opt-in via FEATHER_MULTIPROCESS, default off — no confound).
2. **feather integration levers ALL exonerated** (interleaved, lever-verified, capture-confirmed):
   - FEATHER_NO_GLMEDIA: the unsafe EGL shared-context FFI setup that runs at every startup —
     corruption captured with it disabled. EXONERATED.
   - FEATHER_NO_EGUIPAINT: gui.run entirely skipped — no egui frame at all. EXONERATED.
   - FEATHER_NO_METRICS: the 10s sampler thread. EXONERATED.
   - glplayer thread (media_glvideo_enabled). EXONERATED earlier same way.
3. **Instrumentation sensitivity reconfirmed**: feather under procdump first-chance monitoring shows
   ZERO corruption (like full pageheap) — the race is timing-sensitive enough that passive observation
   perturbs it closed. Implication for all future measurement: passive external instrumentation
   cannot be assumed neutral.
4. **IBAT1 voided — verify lever strings in the deployed binary before any battery** (the build had
   silently never run; `bash script.sh` from msys shells fails oddly — run cargo inline in persistent
   shell_id sessions; python-written scripts need CRLF normalization).

## The respawn-loop discovery

In hot-era rounds feather respawns webviews every ~8 seconds at idle: PainterId (0,1) → (0,2) → (0,3)
→ (0,4), each preceded by "Resuming an already resumed timer", no crash report in between. The loop
is continuous pipeline create/destroy churn — surfman rendering-context registration per webview
(paint.rs register_rendering_context), constellation pipeline setup/teardown, mozjs runtime churn —
exactly the native-lifetime corruption class, and servoshell never exercises it (no session
management). Causality is open: the loop may be corruption's footprint (silent script-thread death →
recovery respawn) or its driver (teardown corruption). FEATHER_NO_RESPAWN lever added (suppresses
re-creation) to discriminate: corruption collapses with the loop broken ⇒ churn implicated.

## The session-restore confound

Battery rounds intended as about:blank intermittently loaded github.com: session restore re-navigates
restored tabs; autosave mutates session.json continuously so rounds differ over time. All previous
"about:blank" results carry this uncertainty. The github-era exonerations (media, JIT, GC timing,
bytecode machinery, sqlite cache, layout/fonts) REMAIN valid because corruption was capture-verified
present in those rounds regardless of which page drove it. Mitigation now standard: delete
session.json every round + grep round logs for content URLs.

## Era variance continues to dominate measurement

Eras alternate hot (continuous corruption, ~4+/min captures) and cold (zero captures even on github)
on a 30-90 minute timescale. Only interleaved era-controlled batteries mean anything, and even they
need replication (the cache-theory lesson). erawatch probes fire batteries when heat returns.

## Current suspect ranking

1. Servo-core pipeline teardown/create cycle (only exercised continuously by feather's session
   management / crash recovery) — includes surfman rendering-context registration churn and the
   constellation pipeline shutdown path.
2. Startup-seeded corruption with continuous detection (damaged freelist blocks recycling).
3. Feather engine glue proper (engine.rs delegate/event pump) — the irreducible embedding difference.
