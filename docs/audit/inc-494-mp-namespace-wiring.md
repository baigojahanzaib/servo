# inc-494: multiprocess pipeline-namespace wiring — upstream-scale backlog item

## Finding (2026-12-09, linux lane)

`PipelineNamespaceInstaller.set_sender` has **no callers anywhere in the tree**.
The content-process → constellation namespace-request path was never wired
upstream: multiprocess content processes host pipelines using the embedder
namespace, and any feature that requests *dynamic* namespace installation
inside a content process hits the (now-softened) unreachable in
`PipelineNamespaceInstaller::install_namespace`.

The service worker manager is the known trigger: it spawns even on url-less
cold start and panicked in mp mode until the stopgap (servo PR: gate
`serviceworker_enabled()` off in mp + downgrade unreachable to log-and-skip).

## Scope of the real fix

Implement namespace-request wiring through the multiprocess bootstrap
channel: content processes need a `GenericSender<PipelineNamespaceRequest>`
route to the constellation, installed during `run_content_process` setup
(the `UnprivilegedContent` bootstrap handshake is the natural carrier).
Until then, multiprocess mode cannot support service workers or any future
feature needing dynamic pipeline namespaces.

Decision record: stopgap chosen over implementation (coordinator, 2026-12-09) —
multi-session upstream-scale work, not worth blocking mp-default.
