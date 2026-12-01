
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
