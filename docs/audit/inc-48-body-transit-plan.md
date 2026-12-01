# Audit increment 48 — POST body transit execution plan (dig completed, pre-implementation)

## Machinery inventory (all verified in-tree)

- **Pull protocol**: net→script `BodyChunkRequest::{Connect,Chunk,Extract}`, script→net
  `BodyChunkResponse::{Chunk(GenericSharedMemory),Done,Error}` (shared/net/request.rs:321).
  Net never holds bytes at interception time — the page's script process owns the stream.
- **Full drain loop exists** in http_loader.rs:922-1010 (the normal network transmission path);
  a single-chunk variant sits in fetch/methods.rs:1168 (cert-override use). Materializing =
  Connect + repeated Chunk until Done, collecting into Vec<u8>.
- **Script-side reconstruction exists**: `stream_from_body_init_bytes` (script/fetch/body.rs:472)
  builds a real ReadableStream from bytes; `SendableBody::InMemory` (body.rs:95) means the
  transmit handler can serve in-memory data — no DOM object needed as source.
  `ExtractedBody` (body.rs:366) is the extraction product type.

## Implementation shape

1. Net, in the interception block of fetch() BEFORE consulting the mediator: if
   `request.body.is_some()`, drain via the chunk protocol into bytes (reuse the
   http_loader loop shape; extract it into a shared helper).
2. Mediator gains `body: Vec<u8>` (empty for bodyless requests — serde-free win).
3. Worker side: fabricate request body via `stream_from_body_init_bytes` +
   ExtractedBody so `e.request.body`/`clone()`/`arrayBuffer()` all work, AND so a
   passthrough `fetch(e.request)` re-streams the bytes through normal script
   machinery automatically (no special casing needed worker-side — the fetch
   pipeline handles it).

## THE one open design decision: non-intervened POST passthrough

If the worker never calls respondWith (fallback to network), the ORIGINAL page→net
body stream has already been drained by step 1 — the network transmission would
send an empty body. Options:
- (a) Net buffers the drained bytes and, on fallback, serves the network upload
  from the buffer instead of the stream. Requires a second body-source path in
  http_loader's transmission loop — invasive but correct.
- (b) Lazy materialization: only drain if... — impossible; the worker needs the
  body to DECIDE whether to intervene. Spec ordering forces materialization.
- (c) Tee-in-script: intercept earlier, in the page's script process, before net
  sees the request — architecturally larger.
Recommendation: (a). The upload loop in http_loader already branches on body
presence; add a `BufferedBody` variant fed by the drained bytes. Bounded:
~1-2h implementation + verification.

## Verification harness (ready)

swtransit.js/swtransittest.html in /tmp/restylebench already POST with custom
headers — extend worker to beacon `e.request.arrayBuffer()` length+hash and the
page to check the echo. Reuse /tmp/launch-transit-test.sh pattern (fresh config
dirs, setsid launch, bracket-trick pkill).
