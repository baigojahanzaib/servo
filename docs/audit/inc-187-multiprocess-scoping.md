# Increment 187 — multiprocess scoping: the subsystem EXISTS and is compiled in; repair-and-enable, not architecture

## The headline correction

Every prior lane reference sized multiprocess as a multi-week architectural
arc. Source audit finds the subsystem already exists, is maintained, and is
compiled into default servo builds:

- `components/constellation/sandboxing.rs` — spawn machinery, sandbox profiles
  (gaol) for Linux/mac. Content types: `ScriptEventLoop` AND `ServiceWorker` —
  exactly the crash containment the spotify SIGSEGV class needed.
- `components/constellation/process_manager.rs`, `event_loop.rs` — feature-
  gated multiprocess paths throughout, currently compiling (visible in build
  warnings).
- `components/servo/Cargo.toml` — `multiprocess` is in the crate's DEFAULT
  feature set (line 21); upstream servoshell builds with it.
- Runtime gated: `Opts.multiprocess` (default false).
- Spawn mechanism: re-exec of the host binary with `--content-process <ipc-token>`.

## What an embedder needs (the whole surface)

1. `servo` crate feature `multiprocess` enabled in the embedding crate's
   dependency (feather used default-features=false without it).
2. `Opts.multiprocess = true`.
3. main() must detect `--content-process <token>` and call
   `servo::run_content_process(token)` before anything else — mirrors
   servoshell cli.rs:30. ~7 lines.
4. Child inherits nothing else — opts/prefs transfer over the IPC channel.

## Open verification questions (empirical, in flight)

- Does a page render end-to-end in multiprocess mode on current feather-engine?
  Bit-rot risk is low (feature compiled+tested in upstream CI?) but unverified.
- Crash containment capstone: a SIGSEGV/panic in a content process should cost
  only its pipeline, not the browser.
- SW containment specifically: ServiceWorker content processes are a separate
  spawn type — do SW installs actually run out-of-process?
- Sandboxing (gaol) is a separate opt (`Opts.sandbox`) — evaluate after basic
  mode works.

## Blast radius if verified

The strongest single architectural lever available to feather: renderer-class
crashes (GC heap corruption, parser bugs, FFI) become per-tab/per-SW events
instead of process death. Combined with the existing per-event-loop panic
recovery (hard_fail=false), the crash-isolation story approaches mainstream
browser shape at dramatically lower implementation cost than assumed.
