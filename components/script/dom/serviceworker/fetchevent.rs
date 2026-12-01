/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use js::jsapi::Heap;
use js::jsval::JSVal;
use js::rust::{HandleObject, HandleValue};
use script_bindings::reflector::reflect_dom_object_with_proto;
use stylo_atoms::Atom;

use crate::dom::bindings::codegen::Bindings::ExtendableEventBinding::ExtendableEventMethods;
use crate::dom::bindings::codegen::Bindings::FetchEventBinding::{
    FetchEventInit, FetchEventMethods,
};
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::event::Event;
use crate::dom::extendableevent::ExtendableEvent;
use crate::dom::fetch::request::Request;
use crate::dom::serviceworkerglobalscope::ServiceWorkerGlobalScope;

/// <https://w3c.github.io/ServiceWorker/#fetch-event>
#[dom_struct]
pub(crate) struct FetchEvent {
    event: ExtendableEvent,
    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-request>
    request: Dom<Request>,
    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-clientid>
    client_id: DOMString,
    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-resultingclientid>
    resulting_client_id: DOMString,
    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-isreload>
    is_reload: bool,
    /// The value passed to respondWith, retained for the response-piping
    /// implementation (net-stack interception, follow-up work). Until that
    /// lands the value is stored but not yet piped anywhere.
    #[ignore_malloc_size_of = "mozjs"]
    respond_with: Heap<JSVal>,
    respond_with_called: std::cell::Cell<bool>,
}

impl FetchEvent {
    /// The value passed to respondWith, if it was called — consumed by the
    /// worker global scope to answer the resource-load mediator.
    pub(crate) fn respond_with_value(&self) -> Option<JSVal> {
        if self.respond_with_called.get() {
            Some(self.respond_with.get())
        } else {
            None
        }
    }

    pub(crate) fn new_inherited(
        request: &Dom<Request>,
        client_id: DOMString,
        resulting_client_id: DOMString,
        is_reload: bool,
    ) -> FetchEvent {
        FetchEvent {
            event: ExtendableEvent::new_inherited(),
            request: Dom::from_ref(&**request),
            client_id,
            resulting_client_id,
            is_reload,
            respond_with: Heap::default(),
            respond_with_called: std::cell::Cell::new(false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        type_: Atom,
        bubbles: bool,
        cancelable: bool,
        request: &Dom<Request>,
        client_id: DOMString,
        resulting_client_id: DOMString,
        is_reload: bool,
    ) -> DomRoot<FetchEvent> {
        Self::new_with_proto(
            cx,
            worker,
            None,
            type_,
            bubbles,
            cancelable,
            request,
            client_id,
            resulting_client_id,
            is_reload,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_proto(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        proto: Option<HandleObject>,
        type_: Atom,
        bubbles: bool,
        cancelable: bool,
        request: &Dom<Request>,
        client_id: DOMString,
        resulting_client_id: DOMString,
        is_reload: bool,
    ) -> DomRoot<FetchEvent> {
        let ev = reflect_dom_object_with_proto(
            cx,
            Box::new(FetchEvent::new_inherited(
                request,
                client_id,
                resulting_client_id,
                is_reload,
            )),
            worker,
            proto,
        );
        {
            let event = ev.upcast::<Event>();
            event.init_event(type_, bubbles, cancelable);
        }
        ev
    }
}

impl FetchEventMethods<crate::DomTypeHolder> for FetchEvent {
    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-fetchevent>
    fn Constructor(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        proto: Option<HandleObject>,
        type_: DOMString,
        init: Option<&FetchEventInit>,
    ) -> Fallible<DomRoot<FetchEvent>> {
        // The spec dictionary marks `request` as required; omitting the init
        // dictionary entirely is therefore a TypeError.
        let init = init.ok_or(Error::Type(c"FetchEventInit with required request member is needed".to_owned()))?;
        Ok(FetchEvent::new_with_proto(
            cx,
            worker,
            proto,
            Atom::from(type_),
            init.parent.parent.bubbles,
            init.parent.parent.cancelable,
            &init.request,
            init.clientId.clone(),
            init.resultingClientId.clone(),
            init.isReload,
        ))
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-request>
    fn Request(&self) -> DomRoot<Request> {
        DomRoot::from_ref(&self.request)
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-clientid>
    fn ClientId(&self) -> DOMString {
        self.client_id.clone()
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-resultingclientid>
    fn ResultingClientId(&self) -> DOMString {
        self.resulting_client_id.clone()
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-isreload>
    fn IsReload(&self) -> bool {
        self.is_reload
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-fetchevent-respondwith>
    fn RespondWith(&self, val: HandleValue) -> Fallible<()> {
        // Spec step: if the dispatch flag is unset or the event is no longer
        // being dispatched, throw InvalidStateError. Approximated here by the
        // single-call rule until the dispatch-flag plumbing lands with the
        // net-stack interception work.
        if self.respond_with_called.get() {
            return Err(Error::InvalidState(None));
        }
        self.respond_with_called.set(true);
        // Rooted for the duration of the call; the stored value is retained
        // for the response-piping implementation to consume.
        self.respond_with.set(val.get());
        Ok(())
    }

    /// <https://dom.spec.whatwg.org/#dom-event-istrusted>
    fn IsTrusted(&self) -> bool {
        self.event.IsTrusted()
    }
}
