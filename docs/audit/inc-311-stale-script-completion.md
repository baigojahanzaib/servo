# inc-311: stale script completions must not crash content

## Evidence

A post-inc-310 ok.ru validation run crashed during initial page load:

```text
panicked at components/script/dom/document/document.rs:3102:18:
called `Option::unwrap()` on a `None` value
[tab-crash] pipeline panicked (tab reloaded by engine)
```

The unwrap was in `Document::asap_script_loaded`, which assumes that every
completing ASAP script is still present in `asap_scripts_set`.

This is highly relevant to the real-hardware ok.ru defect package: after the
crash, the forced-play probe saw `nv:0` (no video element survived/was created)
even though the shell remained alive. Thus the script-content crash is a
plausible mechanism for the observed renderer/page collapse. It is not yet
proof of the original CSS-collapse transition, which still needs hardware or
interactive visual confirmation.

## Mechanism

Document abort/navigation clears pending script state in `Document::abort`:

```rust
*self.asap_scripts_set.borrow_mut() = vec![];
self.asap_in_order_scripts_list.clear();
self.deferred_scripts.clear();
```

The crash log strongly implicates navigation/abort timing: `got 200 response for "https://ok.ru/dk"` appears immediately before the panic while many CDN script responses are still being processed. Classic script completion is also not necessarily synchronous with network EOF:
Servo compiles/instantiates scripts off-thread and then queues the final
`finish_fetching_a_script` task. Module fetches are also task-queue driven. A
completion can therefore already be queued when the document clears its pending
script sets. When it runs afterward, list membership no longer exists. The
same stale-completion shape applies to ASAP, in-order, and deferred scripts.

The pending script sets are the document-side source of truth for whether the
completion remains valid. If the script is absent, the completion is stale (or,
at worst, a duplicate that must not execute again). Crashing the content
process is never correct.

## Change

- `asap_script_loaded` now ignores completion for an ASAP script no longer in
  `asap_scripts_set` instead of unwrapping.
- `PendingInOrderScriptVec::loaded` returns whether the script was still
  pending.
- in-order and deferred completions are ignored with a warning when stale.

This does not change valid completions: scripts still pending in their
document lists execute exactly as before.

## Validation status

Compile/runtime validation is in progress on branch
`devin/inc-311-stale-script-completion`. Required runtime probe: load ok.ru,
confirm no `document.rs` panic, then force video playback and confirm a video
element plus advancing `currentTime`.

## Validation update

- `LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --lib` passes.
- Exact-commit release build completes.
- A 42s ok.ru run after the fix had `panic=0`, `critical=0`, and no stale-completion warning. This is weak positive evidence only: ok.ru redirected to its anonymous login/interstitial in that run, so no video element existed and the original flaky crash path was not necessarily re-exercised (`/home/ubuntu/wltest/inc311-okru.log`, screenshot `/home/ubuntu/wltest/inc311-okru.png`).
- A local abort-navigation fixture (`/home/ubuntu/wltest/scriptabort`) navigated successfully with no panic, but did not emit the stale-completion warning; it is not yet proof that the exact stale task window was hit.
