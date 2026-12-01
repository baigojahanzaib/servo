# Increment 33 — cache-poisoning mechanism narrowed to the abandonment hole (backlog item 3)

Static trace of the abort-protection chain — it EXISTS and is correctly structured where it fires:

- `CachedResource.aborted: Arc<AtomicBool>` is SHARED between the in-flight load and the cache entry (cloned at cache-store time, http_cache.rs:1407) and forwarded to cache-served consumers (line 769)
- `can_be_used_to_answer` rejects aborted entries (line 169) — the guard is correct
- exactly ONE setter exists: `fetch/methods.rs:995` `response.aborted.store(true)` in the `Data::Cancelled` arm
- cancellation reaches that arm only if `done_sender.send(Data::Cancelled)` (http_loader.rs:2847) executes

**The hole shape — prime suspect**: cancellation propagation depends on the EXPLICIT cancel path running. If a load is abandoned by dropping (tab closed, navigation away, element GC'd) rather than explicitly cancelled, the body stream may terminate with the cache entry marked body-complete (`is_done`) while `aborted` is never set — a partial body then answers subsequent full requests. Verify: trace what happens when the fetch consumer drops without cancel — does anything send Cancelled or set the flag on drop of the response body channel? Secondary suspect: the race window between final chunk cache-write and the Cancelled delivery — chunks already committed stay committed.

**Execution-ready next step**: grep the drop path for the response-body receiver; instrument the cache-store completion point to log done-vs-content-length mismatches; repro is documented as 100% reproducible (see defect queue). Fix shape once confirmed: mark body incomplete on abnormal stream end (missing Done sentinel), independent of the aborted flag — the sentinel absence IS the signal.

**Lookup-side refinement (same increment)**: the range-serving path only uses `ResponseBody::Done` bodies — safe. The pin therefore reduces to ONE question: does abnormal stream termination flip the body Receiving→Done with partial content? If yes, the aborted flag is the sole protection and the drop-abandonment hole is confirmed-shaped; if bodies stuck in Receiving just hang consumers instead, the defect shape is a hang not a poison — either way the fix is the same: abnormal end must mark the entry uncacheable. Next dig step: find every Receiving→Done transition site and check which stream-end signals trigger it.
