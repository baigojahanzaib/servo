# Increment 43 — respondWith consumption: complete implementation design (session B step 2)

Everything below is verified API surface discovered by reading the tree — no unknowns remain.

## The chain (all async hops required)

respondWith(promise) → promise resolves to Response → consume body stream → bytes →
serialize CustomResponse{headers, raw_status, body} → fire mediator.response_chan(Some(_)).
Rejection / non-Response / stream failure → send None (network fallback; spec says network
error for rejections — first-cut deviation, document).

## Verified API surfaces

- `FetchEvent.respond_with: Heap<JSVal>` + `respond_with_called: Cell<bool>` (private —
  needs a `pub(crate) fn respond_with_value(&self) -> Option<JSVal>` accessor).
- `Promise::new_with_js_promise(cx: &JSContext, obj: HandleObject) -> RootedPromise` —
  wraps an existing JS promise object (promise.rs:225).
- `promise.append_native_handler(cx: &mut CurrentRealm, handler: &PromiseNativeHandler)`
  (promise.rs:387) — attaches resolve/reject native callbacks via AddPromiseReactions.
- `PromiseNativeHandler::new(cx, &global, Some(Box::new(resolve_cb)), Some(Box::new(reject_cb)))`
  — callback structs implement `trait Callback { fn callback(&self, cx: &mut CurrentRealm, v: Handle<Value>) }`
  (pattern: fontfaceset.rs:573). Non-DOM fields inside need `#[no_trace]` +
  `#[ignore_malloc_size_of = "..."]` (pattern: promise.rs:519).
- GenericCallback<Option<CustomResponse>> (the response_chan) IS Send + Serializable —
  can move into the handler struct directly.
- DOM Response internals (response.rs:42): body lives in ReadableStream — extraction
  MUST go through `consume_body(cx, response, BodyType::Bytes)` (script/fetch/body.rs)
  which itself returns a promise — chain a second native handler inside the first.
  `BodyType::Bytes` — verify exists; Text/Blob/FormData/Json confirmed at response.rs:405-420.
- Status: `response.status: DomRefCell<HttpStatus>` — HttpStatus carries (StatusCode, message).
  Headers: via `self.Headers(cx)` Headers object → iterate into hyper HeaderMap.
- Downcast resolution value: `DomRoot::downcast::<Response>` pattern from rooted object.

## Wiring points

- Worker side: serviceworkerglobalscope.rs `Response(mediator)` arm — after dispatch,
  `event.respond_with_value()` branches: None → send None immediately (current correct
  behavior); Some(val) → object → wrap+native-handler chain. Non-object/undefined → None.
- Recursion guard already landed: interception honors service_workers_mode == All
  (worker-internal fetches set None at fetch.rs:394 — verified pre-existing).
- http_loader.rs:1094 has the spec step-3 scaffold comment marking the spec-intended
  interception site — current insertion at fetch() entry is functionally equivalent for
  http/https; migration optional.

## Harness

swfetch.js respondWith(new Response("INTERCEPTED")) for subres.txt; page reads and
beacons body content. Discriminator: page-fetch beacons INTERCEPTED instead of file bytes.

## Extraction surfaces pinned (implementation-ready continuation)

- `root_from_object_static::<Response>(obj: *mut JSObject) -> Result<DomRoot<Response>, ()>`
  (bindings/conversions.rs:52) — the jsval→typed-DOM extraction primitive; unsafe call.
- Response needs a small accessor added: `pub(crate) fn status_snapshot(&self) -> HttpStatus`
  (status field is module-private; HttpStatus has `.code() -> StatusCode` + `.message() -> &[u8]`).
- Headers: `response.Headers(cx).get_headers_list() -> hyper::HeaderMap` (fetch/headers.rs:314) —
  exactly what CustomResponse.headers needs, zero conversion work.
- Body: `consume_body(cx, &*response, BodyType::Text) -> RootedPromise` — chain a second
  native handler on it. BodyType::Bytes exists but resolves to a Uint8Array needing
  typedarray extraction (get_buffer_source_copy, script_bindings/buffer_source.rs:120);
  Text resolves to a plain JS string — first-cut choice, binary-fidelity upgrade is a
  contained follow-up not affecting architecture.
- Both response_chan copies: GenericCallback is Clone — one copy per handler (fulfill/reject).
- cx juggling: in the worker arm cx is &mut JSContext; `let mut realm = CurrentRealm::assert(cx);`
  (generated-glue pattern) then `promise.append_native_handler(&mut realm, &handler)`.
  Inside Callback::callback cx is already &mut CurrentRealm; consume_body wants &mut JSContext —
  use the deref_mut pattern from promise.rs:197.
- PromiseNativeHandler::new(cx, &global, Some(Box::new(fulfill)), Some(Box::new(reject))) —
  global via self.upcast::<GlobalScope>() or from_current_realm.
- Handler struct boilerplate: `#[derive(JSTraceable, MallocSizeOf)]` +
  `#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]` + on the channel field
  `#[no_trace]` and `#[ignore_malloc_size_of = "channel"]`.
- String extraction from the body-resolution jsval: standard DOMString conversion —
  check how stream callbacks convert string jsvals before writing (one remaining lookup).

## IMPLEMENTATION STATUS (session state — resume here)

Landed on devin/sw-respondwith: full chain implemented and instrumented-verified:
respondWith consumption worker-side (direct-Response discrimination + promise chain +
consume_body + CustomResponse serialization answering the mediator) + net-side consult
with service_workers_mode guard. Verified live log sequence:
`respondWith value present direct-response=true → extraction ok → body handler fired
is_string=true → answering mediator with 17 bytes → [net] mediator answer arrived →
[net] returning intercepted response`.

THE REMAINING BREAK (the only one): the synthetic response returns from fetch() but the
consumer never completes — page fetch promise hangs. Dig direction: compare what
fetch() callers/resource_thread delivery machinery require of a Response beyond
ResponseBody::Done — prime candidates: empty url_list (Response::new leaves it empty),
missing internal_response wiring, resource timing channel protocol, or response-type
filtering rejecting a bare Default response. Next step: read how the fetch task in
resource_thread delivers the returned response to the consumer (the processResponse/
body-chunk protocol) and what a network-produced response carries that the synthetic
one lacks. Debug eprintln instrumentation ([swint]/[rwchain] tags) is in the tree on
this branch — remove or keep per review taste in the final PR.

Also note: the two "shape unmatched" log lines in verification runs are the CORRECT
None-fallback paths (no respondWith for those URLs) — not errors.
