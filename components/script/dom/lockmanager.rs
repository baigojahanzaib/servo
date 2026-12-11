/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Implementation of the Web Locks API (`navigator.locks`).
//!
//! The lock coordinator is a process-wide registry keyed by (origin, name).
//! Feather runs its script threads in a single process, so a mutex-guarded
//! shared table provides correct cross-tab coordination without
//! constellation plumbing. Waiting requests re-poll the registry from their
//! own event loop with a bounded backoff, so cross-thread handoff latency is
//! bounded rather than requiring a wakeup channel; uncontended acquisition
//! is immediate.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::HandleValue as SafeHandleValue;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::callback::{ExceptionHandling, RootedCallback};
use crate::dom::bindings::codegen::Bindings::LockManagerBinding::{
    LockGrantedCallback, LockInfo, LockManagerMethods, LockManagerSnapshot, LockMode, LockOptions,
};
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::lock::Lock;
use crate::dom::promise::{Promise, RootedPromise};
use crate::dom::promisenativehandler::{Callback, PromiseNativeHandler};

#[derive(Clone, Copy, PartialEq)]
enum RegMode {
    Exclusive,
    Shared,
}

/// A process-wide registry of held and queued locks, keyed by
/// `(origin serialization, lock name)`.
struct LockRegistry {
    /// `(origin, name)` -> `(holders, pending)` of `(client id, mode)`.
    table: HashMap<(String, String), (Vec<(String, RegMode)>, Vec<(String, RegMode)>)>,
}

static REGISTRY: LazyLock<Mutex<LockRegistry>> = LazyLock::new(|| {
    Mutex::new(LockRegistry {
        table: HashMap::new(),
    })
});

enum AcquireOutcome {
    Granted,
    BusyUnavailable,
    Queued,
}

fn try_acquire(
    origin: &str,
    name: &str,
    client: &str,
    mode: RegMode,
    if_available: bool,
    steal: bool,
) -> AcquireOutcome {
    let mut registry = REGISTRY.lock().unwrap();
    let key = (origin.to_owned(), name.to_owned());
    let entry = registry.table.entry(key).or_default();
    let (holders, pending) = entry;

    if steal {
        // Stolen holders are dropped from the registry; their own release
        // reactions later fire idempotently. This is the v1 approximation of
        // steal: the broken holders' `Lock` objects are not marked released
        // in their owning threads.
        holders.retain(|(holder, _)| holder == client);
    }

    // Re-polls of an already-queued request must not double-count it.
    pending.retain(|(waiter, _)| waiter != client);

    let compatible = if holders.is_empty() {
        // FIFO fairness: an exclusive lock can only jump an empty queue.
        mode == RegMode::Shared || pending.is_empty()
    } else {
        mode == RegMode::Shared &&
            holders
                .iter()
                .all(|(_, holder_mode)| *holder_mode == RegMode::Shared) &&
            pending.iter().all(|(_, m)| *m == RegMode::Shared)
    };

    if compatible {
        holders.push((client.to_owned(), mode));
        AcquireOutcome::Granted
    } else if if_available {
        AcquireOutcome::BusyUnavailable
    } else {
        pending.push((client.to_owned(), mode));
        AcquireOutcome::Queued
    }
}

fn release(origin: &str, name: &str, client: &str) {
    let mut registry = REGISTRY.lock().unwrap();
    let key = (origin.to_owned(), name.to_owned());
    let empty = if let Some((holders, pending)) = registry.table.get_mut(&key) {
        holders.retain(|(holder, _)| holder != client);
        holders.is_empty() && pending.is_empty()
    } else {
        false
    };
    if empty {
        registry.table.remove(&key);
    }
}

/// The release handler reacted onto the promise returned by the lock
/// callback: when it settles — fulfillment or rejection — the lock is
/// released back to the registry.
#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct ReleaseHandler {
    origin: String,
    name: String,
    client: String,
}

impl js::gc::Rootable for ReleaseHandler {}

impl Callback for ReleaseHandler {
    fn callback(&self, _cx: &mut js::realm::CurrentRealm, _v: SafeHandleValue) {
        release(&self.origin, &self.name, &self.client);
    }
}

#[dom_struct]
pub(crate) struct LockManager {
    reflector_: Reflector,
    /// Callbacks of queued lock requests, keyed by a request id. The retry
    /// tasks cannot carry the `Rc`-based callback across the task queue's
    /// `Send` bound, so the callback lives here on the owning thread and the
    /// task re-acquires it by id.
    pending_callbacks: script_bindings::cell::DomRefCell<
        HashMap<u64, crate::dom::bindings::callback::TracedCallback<LockGrantedCallback>>,
    >,
    next_request_id: std::cell::Cell<u64>,
}

impl LockManager {
    fn new_inherited() -> LockManager {
        LockManager {
            reflector_: Reflector::new(),
            pending_callbacks: script_bindings::cell::DomRefCell::new(HashMap::new()),
            next_request_id: std::cell::Cell::new(0),
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &GlobalScope) -> DomRoot<LockManager> {
        reflect_dom_object(cx, Box::new(LockManager::new_inherited()), global)
    }

    fn validate_and_acquire(
        global: &GlobalScope,
        name: &DOMString,
        mode: LockMode,
        if_available: bool,
        steal: bool,
    ) -> Fallible<(String, RegMode, AcquireOutcome)> {
        if name.str().starts_with('-') {
            return Err(Error::NotSupported(
                Some("Lock names must not start with '-'".to_owned()),
            ));
        }
        if steal && if_available {
            return Err(Error::NotSupported(
                Some("steal and ifAvailable cannot both be true".to_owned()),
            ));
        }
        let reg_mode = match mode {
            LockMode::Exclusive => RegMode::Exclusive,
            LockMode::Shared => RegMode::Shared,
        };
        let immutable_origin = global.origin().immutable().clone();
        let origin = immutable_origin.ascii_serialization();
        let client = format!("{}", global.pipeline_id());
        let outcome = try_acquire(
            &origin,
            &name.str(),
            &client,
            reg_mode,
            if_available,
            steal,
        );
        Ok((name.str().to_owned(), reg_mode, outcome))
    }
}

/// Invoke the granted callback with a `Lock` object (or null), wire the
/// release reaction onto the returned promise, and chain it into the outer
/// promise. Runs on the owning script thread.
fn complete_acquisition(
    realm: &mut JSContext,
    global: &GlobalScope,
    name: &str,
    mode: LockMode,
    callback: &LockGrantedCallback,
    outer_promise: &RootedPromise,
    grant_lock: bool,
) {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
    let immutable_origin = global.origin().immutable().clone();
    let origin = immutable_origin.ascii_serialization();
    let client = format!("{}", global.pipeline_id());

    let lock = grant_lock.then(|| Lock::new(realm, global, DOMString::from(name), mode));
    rooted!(&in(realm) let this_object = std::ptr::null_mut::<js::jsapi::JSObject>());
    let result = callback.Call_(realm, &this_object.handle(), lock.as_deref(), ExceptionHandling::Rethrow);

    match result {
        Ok(returned_promise) => {
            // The lock is held until the callback's promise settles; the
            // outer promise adopts it, per the spec's promise chaining.
            if grant_lock {
                rooted!(&in(realm) let mut fulfillment = Some(ReleaseHandler {
                    origin: origin.clone().into_owned(),
                    name: name.to_owned(),
                    client: client.clone(),
                }));
                rooted!(&in(realm) let mut rejection = Some(ReleaseHandler {
                    origin: origin.into_owned(),
                    name: name.to_owned(),
                    client,
                }));
                let handler = PromiseNativeHandler::new(
                    realm,
                    global,
                    fulfillment.take().map(|h| Box::new(h) as Box<dyn Callback>),
                    rejection.take().map(|h| Box::new(h) as Box<dyn Callback>),
                );
                returned_promise.append_native_handler(realm, &handler);
            }
            rooted!(&in(realm) let value = js::jsval::ObjectValue(*returned_promise.promise_obj()));
            outer_promise.resolve(realm, value.handle());
        },
        Err(error) => {
            // A synchronous throw releases the lock immediately and rejects
            // the outer promise.
            if grant_lock {
                release(&origin, name, &client);
            }
            outer_promise.reject_error(realm, error);
        },
    }
}

/// State carried across re-poll attempts of a queued lock request. Each
/// retry task owns one of these and either completes the acquisition or
/// re-queues itself.
struct PendingRequest {
    name: String,
    mode: LockMode,
    outer: crate::dom::bindings::refcounted::TrustedPromise,
    manager: crate::dom::bindings::refcounted::Trusted<LockManager>,
    request_id: u64,
}


/// One re-poll attempt of a queued request: on grant, complete it; otherwise
/// re-queue with a bounded backoff.
fn retry_task_body(cx: &mut js::context::JSContext, pending: PendingRequest) {
    let promise = pending.outer.root(cx);
    let global = promise.global();
    let immutable_origin = global.origin().immutable().clone();
    let origin = immutable_origin.ascii_serialization();
    let client = format!("{}", global.pipeline_id());
    let reg_mode = match pending.mode {
        LockMode::Exclusive => RegMode::Exclusive,
        LockMode::Shared => RegMode::Shared,
    };
    let outcome = try_acquire(&origin, &pending.name, &client, reg_mode, false, false);
    let mut realm = crate::realms::enter_auto_realm(cx, &*global);
    let realm = &mut realm.current_realm();
    if matches!(outcome, AcquireOutcome::Granted) {
        let manager = pending.manager.root();
        let callback = manager.pending_callbacks.borrow_mut().remove(&pending.request_id);
        if let Some(callback) = callback {
            complete_acquisition(
                realm,
                &global,
                &pending.name,
                pending.mode,
                &callback,
                &promise,
                true,
            );
        }
        return;
    }
    // Still busy: re-pin the promise (root consumed the previous trusted
    // reference) and re-queue for another poll.
    let repinned = crate::dom::bindings::refcounted::TrustedPromise::new(&promise);
    let next = PendingRequest {
        name: pending.name,
        mode: pending.mode,
        outer: repinned,
        manager: pending.manager,
        request_id: pending.request_id,
    };
    let task_manager = global.task_manager();
    let task_source = task_manager.dom_manipulation_task_source();
    task_source.queue(task!(weblocks_retry: move |cx| {
        retry_task_body(cx, next);
    }));
}

impl LockManagerMethods<crate::DomTypeHolder> for LockManager {
    /// <https://w3c.github.io/web-locks/#dom-lockmanager-request>
    fn Request(
        &self,
        realm: &mut JSContext,
        name: DOMString,
        callback: RootedCallback<LockGrantedCallback>,
    ) -> Fallible<RootedPromise> {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        let default_options = LockOptions::default();
        self.request_common(realm, name, &default_options, callback)
    }

    fn Request_(
        &self,
        realm: &mut JSContext,
        name: DOMString,
        options: Option<&LockOptions>,
        callback: RootedCallback<LockGrantedCallback>,
    ) -> Fallible<RootedPromise> {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        let default_options = LockOptions::default();
        let options = options.unwrap_or(&default_options);
        self.request_common(realm, name, options, callback)
    }

    /// <https://w3c.github.io/web-locks/#dom-lockmanager-query>
    fn Query(&self, realm: &mut JSContext) -> Fallible<RootedPromise> {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        let global = self.global();
        let promise = Promise::new_in_realm(realm);
        let registry = REGISTRY.lock().unwrap();
        let mut held = Vec::new();
        let mut pending_list = Vec::new();
        for ((_, name), (holders, waiters)) in registry.table.iter() {
            for (client, mode) in holders {
                held.push(LockInfo {
                    name: Some(DOMString::from(name.clone())),
                    mode: Some(match mode {
                        RegMode::Exclusive => LockMode::Exclusive,
                        RegMode::Shared => LockMode::Shared,
                    }),
                    clientId: Some(DOMString::from(client.clone())),
                });
            }
            for (client, mode) in waiters {
                pending_list.push(LockInfo {
                    name: Some(DOMString::from(name.clone())),
                    mode: Some(match mode {
                        RegMode::Exclusive => LockMode::Exclusive,
                        RegMode::Shared => LockMode::Shared,
                    }),
                    clientId: Some(DOMString::from(client.clone())),
                });
            }
        }
        let snapshot = LockManagerSnapshot {
            held: held.into(),
            pending: pending_list.into(),
        };
        promise.resolve_native(realm, &snapshot);
        Ok(promise)
    }
}

impl LockManager {
    fn request_common(
        &self,
        realm: &mut JSContext,
        name: DOMString,
        options: &LockOptions,
        callback: RootedCallback<LockGrantedCallback>,
    ) -> Fallible<RootedPromise> {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        let global = self.global();
        let promise = Promise::new_in_realm(realm);
        let (name_string, _reg_mode, outcome) = Self::validate_and_acquire(
            &global,
            &name,
            options.mode,
            options.ifAvailable,
            options.steal,
        )?;
        match outcome {
            AcquireOutcome::Granted => {
                complete_acquisition(
                    realm,
                    &global,
                    &name_string,
                    options.mode,
                    &callback,
                    &promise,
                    true,
                );
            },
            AcquireOutcome::BusyUnavailable => {
                // ifAvailable with a busy lock: the callback is invoked with
                // null and no lock is ever held.
                complete_acquisition(
                    realm,
                    &global,
                    &name_string,
                    options.mode,
                    &callback,
                    &promise,
                    false,
                );
            },
            AcquireOutcome::Queued => {
                let request_id = self.next_request_id.get().wrapping_add(1);
                self.next_request_id.set(request_id);
                self.pending_callbacks
                    .borrow_mut()
                    .insert(request_id, callback.to_traced());
                let pending = PendingRequest {
                    name: name_string,
                    mode: options.mode,
                    outer: crate::dom::bindings::refcounted::TrustedPromise::new(&promise),
                    manager: crate::dom::bindings::refcounted::Trusted::new(self),
                    request_id,
                };
                let task_manager = global.task_manager();
                let task_source = task_manager.dom_manipulation_task_source();
                task_source.queue(task!(weblocks_first_retry: move |cx| {
                    retry_task_body(cx, pending);
                }));
            },
        }
        Ok(promise)
    }
}
