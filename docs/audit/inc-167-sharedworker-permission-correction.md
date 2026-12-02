# Audit increment 167 — SharedWorker exonerated; notification permission end-to-end closed

## Correction to inc-157

inc-157 recorded SharedWorker echo as verified-negative ("roundtrip broken,
dig entry points banked"). **Wrong**: instrumentation of the full connect
chain (constructor → entangled ports → Connect dispatch → execution-ready
gating) showed every point firing correctly. Bisection of the probe page
isolated the actual culprit: the page also called
`Notification.requestPermission()`, which synchronously deadlocked the
entire script thread waiting for an embedder prompt answer that never came
(see the fix in the commit that references this increment). The SharedWorker
roundtrip itself works: verified `ping` → `echo:ping` across the entangled
ports on a clean page. **Lesson recorded: multi-feature probe pages
cross-contaminate — when a failure appears, isolate features before
verdict.**

## Notification permission — arc closed end-to-end

The synchronous-block defect was fixed by making `RequestPermission` use the
async permission infrastructure (`request_permission_to_use_async`, the
geolocation pattern). Post-fix verification on feather with the merged
engine:

```
T:L|requested|perm:granted|timer-alive
```

- `requested` — the call returns immediately (no freeze)
- `perm:granted` — the promise **settles** through the full chain: servo
  async prompt → feather delegate pending queue → decision → response
  callback → promise resolution
- `timer-alive` — page event loop fully functional throughout

The feather shell's permission plumbing (per-origin persisted store, pending
queue, prompt UI, auto-grant testing hook) already existed for geolocation
and required no changes — the missing piece was entirely servo-side. Sites
requesting notification permission no longer freeze, and with a user or
policy answering the prompt the feature now genuinely works. The master
table's Notifications row should read IMPLEMENTED-verified (pending the
prompt-UI interaction itself, which shares the already-verified geolocation
path).
