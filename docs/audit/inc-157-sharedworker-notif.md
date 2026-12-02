# Audit increment 157 — SharedWorker roundtrip + Notification permission verified-negative

## Method

Probe constructs a `SharedWorker`, posts a message expecting an echo, and
constructs a `Notification` plus `requestPermission()`. Run in servo (feather
shell) and headless Chrome. Focus-managed to rule out the Xvfb throttle
artifact (echo/permission are task-driven, not timers — confirmed unchanged
after window focus).

## Results

| step | Chrome | servo |
|---|---|---|
| `typeof SharedWorker` | function | function |
| echo roundtrip (`port.postMessage` → reply) | `got:echo:ping` | **never arrives** |
| `new Notification(...)` | constructs | constructs (`notif-created:hi`) |
| `Notification.requestPermission()` promise | resolves (`denied` in headless) | **never settles** |

## Analysis

**SharedWorker**: the implementation is substantial (sharedworker.rs +
sharedworkerglobalscope.rs ≈ 1574 lines — connect pipeline, port wiring all
present), so the roundtrip failure is a wiring defect, not absence. Dig
entry point: `send_connect_to_created_worker` → `SharedWorkerScriptMsg::Connect`
— verify the connect message reaches the worker script thread and the
`onconnect` handler dispatches. Impact: LOW — census already rates shared
workers rare on real sites; no site class depends on them critically.

**Notifications**: constructor works but the permission request never
settles — the permission-decision roundtrip into the embedder is missing or
unwired. For feather this is shell-cooperative: the shell needs a permission
UI surface anyway, so the honest verdict is the notifications row stays
PARTIAL pending an embedder permission framework — same class as the
geolocation/permissioning work the shell already has patterns for.

Both rows: verified-negative, documented, neither blocking a known
daily-driver site class.
