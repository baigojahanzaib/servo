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
