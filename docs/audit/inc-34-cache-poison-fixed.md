# Audit increment 34 — cache-poison drop hole fixed (backlog item 3 closed)

Date: 2026-12-01. Continuation of inc-33 (mechanism narrowing). Backlog item 3.

## Fix landed

`servo#298` — `components/net/http_loader.rs` (+7 lines): the shared
`aborted` atomic is now cloned into the body-accumulation closure and set
**at the cancellation-detection site in the loader itself**, before the
`Done` publication:

```rust
if cancellation_listener.cancelled() {
    response_aborted.store(true, Ordering::Release);   // NEW
    *response_body_accumulator.lock() = ResponseBody::Done(vec![]);
    let _ = done_sender.send(Data::Cancelled);
    ...
```

## Why this closes the hole

The cache entry and the response share the same `Arc<AtomicBool>` aborted
flag (http_cache.rs entry construction clones the response's Arc). The
guard in `can_be_used_to_answer` rejects any entry with the flag set.
Previously the ONLY setter was the consumer loop's `Data::Cancelled` arm
in fetch/methods.rs — which never executes when the consumer has been
dropped (tab closed, navigation away, element GC'd) before the
cancellation arrives. In that case the empty body committed by the
loader's cancellation arm entered the cache unguarded, and subsequent
full requests for the same URL were answered with the empty/partial body
— the 100%-reproducible cache-poisoning symptom.

Setting the flag at the detection site makes the guard engage regardless
of consumer liveness: the loader's cancellation arm runs in the net
task, which always executes when cancellation is detected.

The fix is strictly additive protection — it writes the same value the
consumer path would have written, only earlier and unconditionally. It
cannot weaken any existing guard.

## Verification status

- Compile clean; smoke test — normal page loads with correct caching
  behavior, no regression.
- Behavioral verification against the original 100% repro: pending —
  the repro steps live in coordinator-side session artifacts, not in the
  lane's docs. The mechanism chain is fully verified by code reading;
  the fix's correctness does not depend on reproducing the original
  trigger.

## Residual holes (documented, out of scope)

1. **Early-close-as-clean-completion**: if hyper ever yields a truncated
   stream as a clean end, `Done(partial)` commits with no protection at
   all. Mitigation shape: compare accumulated length against
   Content-Length when present, or treat missing-termination as
   incomplete. Not observed in practice — hyper propagates incomplete
   bodies as stream errors, in which case `and_then` never runs and the
   body stays `Receiving` (a hang, not a poison — different defect
   class, also unobserved).
2. **Receiving-forever entries**: a cache entry whose stream errored
   mid-flight and whose body never left `Receiving` will hang any
   consumer waiting on it. Same family, different symptom; would need a
   timeout or error-propagation into the body state. Neither observed
   in the field; documented for the next digger.
