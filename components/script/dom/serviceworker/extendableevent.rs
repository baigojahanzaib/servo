/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::{HandleObject, HandleValue};
use script_bindings::reflector::reflect_dom_object_with_proto;
use stylo_atoms::Atom;

use crate::dom::bindings::codegen::Bindings::EventBinding::EventMethods;
use crate::dom::bindings::codegen::Bindings::ExtendableEventBinding::{
    ExtendableEventInit, ExtendableEventMethods,
};
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::event::Event;
use crate::dom::serviceworkerglobalscope::ServiceWorkerGlobalScope;

// https://w3c.github.io/ServiceWorker/#extendable-event
#[dom_struct]
pub(crate) struct ExtendableEvent {
    event: Event,
    extensions_allowed: bool,
    /// Promises passed to waitUntil — the event's extended lifetime. Drained
    /// by the dispatcher after the event completes dispatch. Heap-wrapped so
    /// the values are properly traced across GCs while the event lives.
    #[ignore_malloc_size_of = "mozjs"]
    extended_promises: script_bindings::cell::DomRefCell<Vec<Box<js::jsapi::Heap<js::jsval::JSVal>>>>,
}

impl ExtendableEvent {
    pub(crate) fn new_inherited() -> ExtendableEvent {
        ExtendableEvent {
            event: Event::new_inherited(),
            extensions_allowed: true,
            extended_promises: script_bindings::cell::DomRefCell::new(Vec::new()),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        type_: Atom,
        bubbles: bool,
        cancelable: bool,
    ) -> DomRoot<ExtendableEvent> {
        Self::new_with_proto(cx, worker, None, type_, bubbles, cancelable)
    }

    fn new_with_proto(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        proto: Option<HandleObject>,
        type_: Atom,
        bubbles: bool,
        cancelable: bool,
    ) -> DomRoot<ExtendableEvent> {
        let ev = reflect_dom_object_with_proto(
            cx,
            Box::new(ExtendableEvent::new_inherited()),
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

impl ExtendableEvent {
    /// Borrow the extended-lifetime promises collected during dispatch.
    ///
    /// The values must be read out of the live `Heap` cells at the point of
    /// use and immediately rooted: draining them into bare `JSVal`s untraces
    /// them, and any GC in the window before use can move or collect the
    /// promise objects, leaving dangling pointers behind.
    pub(crate) fn borrow_extended_promises(
        &self,
    ) -> std::cell::Ref<'_, Vec<Box<js::jsapi::Heap<js::jsval::JSVal>>>> {
        self.extended_promises.borrow()
    }
}

impl ExtendableEventMethods<crate::DomTypeHolder> for ExtendableEvent {
    /// <https://w3c.github.io/ServiceWorker/#dom-extendableevent-extendableevent>
    fn Constructor(
        cx: &mut JSContext,
        worker: &ServiceWorkerGlobalScope,
        proto: Option<HandleObject>,
        type_: DOMString,
        init: &ExtendableEventInit,
    ) -> Fallible<DomRoot<ExtendableEvent>> {
        Ok(ExtendableEvent::new_with_proto(
            cx,
            worker,
            proto,
            Atom::from(type_),
            init.parent.bubbles,
            init.parent.cancelable,
        ))
    }

    /// <https://w3c.github.io/ServiceWorker/#wait-until-method>
    fn WaitUntil(&self, val: HandleValue) -> ErrorResult {
        // Step 1
        if !self.extensions_allowed {
            return Err(Error::InvalidState(None));
        }
        // Step 2: add the promise to the event's extended lifetime promises.
        // Drained by the dispatcher immediately after dispatch completes.
        // Safety: a Heap value must be set in its final memory location —
        // the write barrier records the containing cell's address. Setting
        // before the move into the Vec (or letting a Vec realloc move it
        // afterwards) leaves the barrier pointing at stale memory, so the
        // value escapes GC tracing and is collected underfoot. The Box
        // allocation never moves once created; the Vec only moves the box.
        let mut promises = self.extended_promises.borrow_mut();
        promises.push(Box::new(js::jsapi::Heap::default()));
        promises.last().unwrap().set(val.get());
        Ok(())
    }

    /// <https://dom.spec.whatwg.org/#dom-event-istrusted>
    fn IsTrusted(&self) -> bool {
        self.event.IsTrusted()
    }
}
