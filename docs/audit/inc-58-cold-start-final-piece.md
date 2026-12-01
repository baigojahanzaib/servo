# Audit increment 58 — offline cold start: the final piece, precisely characterized

## The question

With registration persistence landed, everything offline works after the
first page load post-restart. What exactly remains for fully-offline cold
start (first navigation after browser launch intercepted from cache)?

## Two missing pieces, precisely bounded

1. **Navigation-time manager spawn** (mechanical, ~1-2h): hook pipeline
   creation in constellation; if `<config>/serviceworkers/<origin>/
   registrations.bin` exists, spawn the manager using the same path as the
   job-triggered Entry::Vacant logic. Origin sanitization duplicated or
   factored. Race note: the very first document fetch may already be in
   flight before the manager's mediator registration lands in net — strict
   ordering would need a roundtrip; pragmatic spawning-first likely wins in
   practice but is not guaranteed.
2. **Lazy-spawn-on-interception** (THE architectural piece): with the manager
   present, the restored registration is threadless — interception currently
   falls back to network when active_worker is None. Spawning on interception
   needs ScopeThings without a register job, and the re-register trick (jobs
   carry valid scope things) does not apply. ScopeThings embeds worker load
   origin (a pipeline association), init channels, policy container —
   reconstructing it synthetically is the architectural work inc-56 predicted.

## Recommendation

Defer unless offline-cold-start becomes a demonstrated user requirement. The
realistic usage shape — restart browser online or load the shell once — is
fully covered. This is upstream-shaped work either way: servo's ScopeThings
design ties worker bootstrapping to a registering document, which spec-wise
should be origin-global state instead. If ever done, the right frame is
decoupling ScopeThings from the job, not synthesizing fake jobs.
