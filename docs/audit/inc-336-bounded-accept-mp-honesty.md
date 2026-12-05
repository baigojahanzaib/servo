# Audit increment 336 — bounded content-process connect + mp honesty corrections

2026-12-05 22:25 UTC. Author: windows child session (heap-corruption dig).

## Defect confirmed and fixed: unbounded child-connect wait

External review claim verified against source: the Windows
`spawn_multiprocess` blocked in `IpcOneShotServer::accept()` with no timeout
after spawning the child. A child dying before connect — not hypothetical:
content-process corruption is capture-verified in this dig — would hang the
constellation forever: full browser stall, the exact failure mp exists to
prevent.

Fix (servo@23d2dd3): accept runs in a helper thread; the constellation waits
on a crossbeam `recv_timeout` of 10s. Timeout path kills+reaps the child and
fails the spawn with `IpcError::Io(TimedOut)`. Helper thread leaks only in
the never-connects case. Compiled clean, deployed, measurement harness
running on the fixed binary.

## mp honesty corrections (banked for all future claims)

1. **Windows mp children are unsandboxed.** The windows spawn path uses
   `Process::Unsandboxed`; `content_process_sandbox_profile` is unsupported
   on Windows (hard exit if requested). mp buys memory isolation and crash
   containment — NOT security sandboxing. Any ship claim must say stability,
   not security.

2. **mp is not one-process-per-tab.** Script event loops are shared within
   related browsing-context groups; process reuse means a content-process
   death can affect multiple related tabs. Recovery verification must cover
   related pairs and unrelated tabs separately.

3. **No active recovery on process death.** Verified live: killing a content
   process leaves main+others alive 10s+ but nothing reloads the dead tab.
   Detection is passive: lifeline reaping plus send-error on the next
   interaction (handle_send_error → handle_panic_in_webview, which builds the
   crash-page replacement pipeline). An idle dead tab sits dead indefinitely.
   Active-detection candidate: hook RemoveProcess to trigger the panic path
   for resident pipelines — needs a process↔pipeline residency mapping the
   constellation doesn't currently keep.
