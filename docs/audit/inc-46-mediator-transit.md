# Audit increment 46 — mediator method+headers transit

## The gap

inc-42/43's mediator carried only the URL: every intercepted request arrived
worker-side as a plain GET with empty headers. That made interception wrong for
anything but static GET assets — a worker keying behavior on `request.method`
(API-vs-asset routing is the standard SW pattern) or reading auth/accept headers
saw fabricated values.

## The change

`CustomResponseMediator` now carries `method` (verbatim string) and `headers`
(full HeaderMap, hyper_serde roundtrip like CustomResponse). Net side populates
from the real request at interception time. Worker side uses a new
`Request::override_method_and_headers` helper that populates BOTH the inner net
request AND the DOM Headers object — the dual representation means populating
only one would leave `e.request.headers.get()` empty.

## Deliberate exclusion: bodies

Request bodies do NOT transit. Net-side bodies are streaming channel constructs
(`RequestBody` with an IPC chunk-request protocol back to script) — there are no
materialized bytes at interception time to copy into the mediator. Materializing
means driving the chunk protocol to completion before dispatching the fetch
event, then reconstructing a stream worker-side (`stream_from_body_init_bytes`
machinery exists and is the right shape). Contained but multi-hour; documented
as the follow-up. Until then intercepted POSTs arrive bodiless — workers that
care about POST bodies will misbehave, but method/header-correct interception
covers the dominant routing use cases.

## Verification harness

swtransittest.html: page does `fetch("apiendpoint", {method: "POST", headers:
{"X-Custom-Auth": "token-42"}})`; worker beacons `e.request.method` and
`headers.get("x-custom-auth")` back. Pre-fix expectation: method=GET xcustom=null.
Post-fix VERIFIED: `transit-method=POST xcustom=token-42` — the worker observed
the real POST method and the custom header value — plus `TRANSIT-GOT
[API-RESPONSE]` (interception served content) with zero panics. Method/header-
correct interception is live.
