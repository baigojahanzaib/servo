/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#![cfg_attr(crown, allow(crown::jscontext_first_arg))]

use std::sync::Arc;
use std::ops::DerefMut;
use std::sync::atomic::AtomicBool;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, after};
#[cfg(feature = "devtools")]
use devtools_traits::DevtoolScriptControlMsg;
use dom_struct::dom_struct;
use stylo_atoms::Atom;
use fonts::FontContext;
use js::context::{JSContext, RawJSContext};
use js::typedarray::{ArrayBufferViewU8, TypedArray};
use js::realm::CurrentRealm;
use js::rust::HandleValue;
use js::jsapi::{IsPromiseObject, JS_AddInterruptCallback};
use js::jsval::UndefinedValue;
use net_traits::CustomResponseMediator;
use net_traits::blob_url_store::UrlWithBlobClaim;
use net_traits::request::{
    CredentialsMode, Destination, InsecureRequestsPolicy, ParserMetadata, Referrer, RequestBuilder,
};
use rand::random;
use script_bindings::interfaces::HasOrigin;
use servo_base::generic_channel::{GenericReceiver, GenericSend, GenericSender, RoutedReceiver};
use servo_base::id::{PipelineId, ScriptEventLoopId, ServiceWorkerId, ServiceWorkerRegistrationId};
use servo_config::pref;
use servo_constellation_traits::{
    ScopeThings, ServiceWorkerMsg, WorkerGlobalScopeInit, WorkerScriptLoadOrigin,
};
use net_traits::CustomResponse;
use net_traits::http_status::HttpStatus;
use servo_base::generic_channel::GenericCallback;
use servo_url::{MutableOrigin, ServoUrl};
use style::thread_state::{self, ThreadState};

use crate::dom::abstractworker::WorkerScriptMsg;
use crate::dom::abstractworkerglobalscope::{WorkerEventLoopMethods, run_worker_event_loop};
use crate::dom::bindings::codegen::Bindings::ClientBinding::FrameType;
use crate::dom::bindings::codegen::Bindings::ServiceWorkerGlobalScopeBinding;
use crate::dom::bindings::codegen::Bindings::ServiceWorkerGlobalScopeBinding::ServiceWorkerGlobalScopeMethods;
use crate::dom::bindings::codegen::Bindings::WorkerBinding::WorkerType;
use crate::dom::bindings::codegen::UnionTypes::ClientOrServiceWorkerOrMessagePort;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{DomRoot, MutNullableDom};
use crate::dom::CookieStore;
use crate::dom::serviceworker::serviceworkerregistration::ServiceWorkerRegistration;
use crate::dom::bindings::str::DOMString;
use crate::dom::bindings::structuredclone;
use crate::dom::bindings::trace::CustomTraceable;
use crate::dom::bindings::utils::define_all_exposed_interfaces;
use crate::dom::client::Client;
use crate::dom::csp::Violation;
#[cfg(feature = "devtools")]
use crate::dom::debugger::debuggerglobalscope::DebuggerGlobalScope;
use crate::dom::dedicatedworkerglobalscope::AutoWorkerReset;
use crate::dom::event::Event;
use crate::dom::eventtarget::EventTarget;
use crate::dom::extendableevent::ExtendableEvent;
use crate::dom::bindings::root::Dom;
use crate::dom::extendablemessageevent::ExtendableMessageEvent;
use crate::dom::fetch::request::Request;
use crate::dom::fetch::response::Response;
use crate::dom::promisenativehandler::{Callback, PromiseNativeHandler};
use crate::dom::bindings::conversions::root_from_object_static;
use crate::fetch::body::{BodyType, consume_body};
use crate::dom::fetchevent::FetchEvent;
use crate::dom::globalscope::GlobalScope;
use crate::dom::{Promise, RootedPromise};
#[cfg(feature = "webgpu")]
use crate::dom::webgpu::identityhub::IdentityHub;
use crate::dom::worker::TrustedWorkerAddress;
use crate::dom::workerglobalscope::{
    WorkerDebuggerGlobalScope, WorkerDevtoolsControlMsg, WorkerGlobalScope,
};
use crate::fetch::fetch::{CspViolationsProcessor, load_whole_resource};
use crate::messaging::{CommonScriptMsg, ScriptEventLoopSender};
use crate::realms::enter_auto_realm;
use crate::runtime::script_runtime::{IntroductionType, Runtime, ThreadSafeJSContext};
use crate::scripting::fetching_options::ScriptFetchOptions;
use crate::scripting::script_execution::{RethrowErrors, ScriptOptions};
use crate::tasks::task_queue::{QueuedTask, QueuedTaskConversion, TaskQueue};

/// Messages used to control service worker event loop
#[derive(MallocSizeOf)]
pub(crate) enum ServiceWorkerScriptMsg {
    /// Message common to all workers
    CommonWorker(WorkerScriptMsg),
    /// Message to request a custom response by the service worker
    Response(CustomResponseMediator),
    /// Wake-up call from the task queue.
    WakeUp,
    /// Message to set online state on service worker
    SetNetworkOnlineState(bool),
    /// Dispatch the activate event — sent by the manager when activation
    /// actually completes, rather than at worker boot.
    DispatchActivate,
}

impl QueuedTaskConversion for ServiceWorkerScriptMsg {
    fn pipeline_id(&self) -> Option<PipelineId> {
        // Workers always return None, since the pipeline_id is only used to check for document activity,
        // and this check does not apply to worker event-loops.
        None
    }

    fn into_queued_task(self) -> Option<QueuedTask> {
        let script_msg = match self {
            ServiceWorkerScriptMsg::CommonWorker(WorkerScriptMsg::Common(script_msg)) => script_msg,
            _ => return None,
        };
        let (event_category, task, pipeline_id, task_source) = match script_msg {
            CommonScriptMsg::Task(category, boxed, pipeline_id, task_source) => {
                (category, boxed, pipeline_id, task_source)
            },
            _ => return None,
        };
        Some(QueuedTask {
            worker: None,
            event_category,
            task,
            pipeline_id,
            task_source,
        })
    }

    fn from_queued_task(queued_task: QueuedTask) -> Self {
        let script_msg = CommonScriptMsg::Task(
            queued_task.event_category,
            queued_task.task,
            queued_task.pipeline_id,
            queued_task.task_source,
        );
        ServiceWorkerScriptMsg::CommonWorker(WorkerScriptMsg::Common(script_msg))
    }

    fn inactive_msg() -> Self {
        // Inactive is only relevant in the context of a browsing-context event-loop.
        panic!("Workers should never receive messages marked as inactive");
    }

    fn wake_up_msg() -> Self {
        ServiceWorkerScriptMsg::WakeUp
    }

    fn is_wake_up(&self) -> bool {
        matches!(self, ServiceWorkerScriptMsg::WakeUp)
    }
}

/// Messages sent from the owning registration.
pub(crate) enum ServiceWorkerControlMsg {
    /// Shutdown.
    Exit,
}

pub(crate) enum MixedMessage {
    ServiceWorker(ServiceWorkerScriptMsg),
    #[cfg(feature = "devtools")]
    Devtools(DevtoolScriptControlMsg),
    Control(ServiceWorkerControlMsg),
    Timer,
}

struct ServiceWorkerCspProcessor {}

impl CspViolationsProcessor for ServiceWorkerCspProcessor {
    fn process_csp_violations(&self, _cx: &mut JSContext, _violations: Vec<Violation>) {}
}

#[dom_struct]
pub(crate) struct ServiceWorkerGlobalScope {
    workerglobalscope: WorkerGlobalScope,

    #[no_trace]
    task_queue: TaskQueue<ServiceWorkerScriptMsg>,

    own_sender: Sender<ServiceWorkerScriptMsg>,

    /// A port on which a single "time-out" message can be received,
    /// indicating the sw should stop running,
    /// while still draining the task-queue
    // and running all enqueued, and not cancelled, tasks.
    #[no_trace]
    time_out_port: Receiver<Instant>,

    #[no_trace]
    swmanager_sender: GenericSender<ServiceWorkerMsg>,

    #[no_trace]
    scope_url: ServoUrl,

    /// Used to mimic the intent of
    /// <https://w3c.github.io/ServiceWorker/#dfn-containing-service-worker-registration>
    #[no_trace]
    registration_id: ServiceWorkerRegistrationId,

    /// <https://cookiestore.spec.whatwg.org/#globals>
    cookie_store: MutNullableDom<CookieStore>,

    /// A receiver of control messages,
    /// currently only used to signal shutdown.
    #[no_trace]
    control_receiver: Receiver<ServiceWorkerControlMsg>,

    #[no_trace]
    worker_id: ServiceWorkerId,
}

impl WorkerEventLoopMethods for ServiceWorkerGlobalScope {
    type WorkerMsg = ServiceWorkerScriptMsg;
    type ControlMsg = ServiceWorkerControlMsg;
    type Event = MixedMessage;

    fn task_queue(&self) -> &TaskQueue<ServiceWorkerScriptMsg> {
        &self.task_queue
    }

    fn handle_event(&self, event: MixedMessage, cx: &mut JSContext) -> bool {
        self.handle_mixed_message(event, cx)
    }

    fn handle_worker_post_event(
        &self,
        _worker: &TrustedWorkerAddress,
    ) -> Option<AutoWorkerReset<'_>> {
        None
    }

    fn from_control_msg(msg: ServiceWorkerControlMsg) -> MixedMessage {
        MixedMessage::Control(msg)
    }

    fn from_worker_msg(msg: ServiceWorkerScriptMsg) -> MixedMessage {
        MixedMessage::ServiceWorker(msg)
    }

    #[cfg(feature = "devtools")]
    fn from_devtools_msg(msg: DevtoolScriptControlMsg) -> MixedMessage {
        MixedMessage::Devtools(msg)
    }

    fn from_timer_msg() -> MixedMessage {
        MixedMessage::Timer
    }

    fn control_receiver(&self) -> &Receiver<ServiceWorkerControlMsg> {
        &self.control_receiver
    }
}

impl ServiceWorkerGlobalScope {
    #[allow(clippy::too_many_arguments)]
    fn new_inherited(
        init: WorkerGlobalScopeInit,
        worker_url: ServoUrl,
        from_devtools_receiver: Option<RoutedReceiver<WorkerDevtoolsControlMsg>>,
        runtime: Runtime,
        own_sender: Sender<ServiceWorkerScriptMsg>,
        receiver: Receiver<ServiceWorkerScriptMsg>,
        time_out_port: Receiver<Instant>,
        swmanager_sender: GenericSender<ServiceWorkerMsg>,
        scope_url: ServoUrl,
        registration_id: ServiceWorkerRegistrationId,
        control_receiver: Receiver<ServiceWorkerControlMsg>,
        closing: Arc<AtomicBool>,
        font_context: Arc<FontContext>,
        worker_id: ServiceWorkerId,
    ) -> ServiceWorkerGlobalScope {
        ServiceWorkerGlobalScope {
            workerglobalscope: WorkerGlobalScope::new_inherited(
                init,
                DOMString::new(),
                WorkerType::Classic, // FIXME(cybai): Should be provided from `Run Service Worker`
                worker_url,
                runtime,
                from_devtools_receiver,
                closing,
                #[cfg(feature = "webgpu")]
                Arc::new(IdentityHub::default()),
                // FIXME: investigate what environment this value comes from for service workers.
                InsecureRequestsPolicy::DoNotUpgrade,
                font_context,
                Some(ScriptEventLoopSender::ServiceWorker(own_sender.clone())),
            ),
            task_queue: TaskQueue::new(receiver),
            own_sender,
            time_out_port,
            swmanager_sender,
            scope_url,
            registration_id,
            cookie_store: Default::default(),
            control_receiver,
            worker_id,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        init: WorkerGlobalScopeInit,
        worker_url: ServoUrl,
        from_devtools_receiver: Option<RoutedReceiver<WorkerDevtoolsControlMsg>>,
        runtime: Runtime,
        own_sender: Sender<ServiceWorkerScriptMsg>,
        receiver: Receiver<ServiceWorkerScriptMsg>,
        time_out_port: Receiver<Instant>,
        swmanager_sender: GenericSender<ServiceWorkerMsg>,
        scope_url: ServoUrl,
        registration_id: ServiceWorkerRegistrationId,
        control_receiver: Receiver<ServiceWorkerControlMsg>,
        closing: Arc<AtomicBool>,
        font_context: Arc<FontContext>,
        debugger_global: Option<&WorkerDebuggerGlobalScope>,
        worker_id: ServiceWorkerId,
        cx: &mut JSContext,
    ) -> DomRoot<ServiceWorkerGlobalScope> {
        let scope = Box::new(ServiceWorkerGlobalScope::new_inherited(
            init,
            worker_url,
            from_devtools_receiver,
            runtime,
            own_sender,
            receiver,
            time_out_port,
            swmanager_sender,
            scope_url,
            registration_id,
            control_receiver,
            closing,
            font_context,
            worker_id,
        ));
        let scope = ServiceWorkerGlobalScopeBinding::Wrap::<crate::DomTypeHolder>(
            cx,
            &scope.origin(),
            scope,
        );
        #[cfg(feature = "devtools")]
        scope
            .upcast::<WorkerGlobalScope>()
            .init_debugger_global(debugger_global, cx);

        scope
    }

    /// <https://w3c.github.io/ServiceWorker/#run-service-worker-algorithm>
    #[expect(unsafe_code)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_serviceworker_scope(
        registration_id: ServiceWorkerRegistrationId,
        scope_things: ScopeThings,
        own_sender: Sender<ServiceWorkerScriptMsg>,
        receiver: Receiver<ServiceWorkerScriptMsg>,
        devtools_receiver: Option<GenericReceiver<WorkerDevtoolsControlMsg>>,
        swmanager_sender: GenericSender<ServiceWorkerMsg>,
        scope_url: ServoUrl,
        control_receiver: Receiver<ServiceWorkerControlMsg>,
        context_sender: Sender<ThreadSafeJSContext>,
        closing: Arc<AtomicBool>,
        font_context: Arc<FontContext>,
        worker_id: ServiceWorkerId,
    ) -> JoinHandle<()> {
        let ScopeThings {
            script_url,
            init,
            worker_load_origin,
            ..
        } = scope_things;

        let serialized_worker_url = script_url.to_string();
        let origin = scope_url.origin();
        thread::Builder::new()
            .name(format!("SW:{}", script_url.debug_compact()))
            .spawn(move || {
                thread_state::initialize(ThreadState::SCRIPT | ThreadState::IN_WORKER);
                // There is no parent event loop to inherit from:
                // the service worker manager thread has none installed,
                // so each service worker gets its own, like shared workers do.
                ScriptEventLoopId::install(ScriptEventLoopId::new());
                let script_event_loop_sender =
                    ScriptEventLoopSender::ServiceWorker(own_sender.clone());
                let runtime = Runtime::new(Some(script_event_loop_sender.clone()));
                // SAFETY: We are in a new thread, so this first cx.
                // It is OK to have it separated of runtime here,
                // because it will never outlive it (runtime destruction happens at the end of this function
                let mut cx = unsafe { runtime.cx() };
                let cx = &mut cx;
                let context_for_interrupt = runtime.thread_safe_js_context();
                let _ = context_sender.send(context_for_interrupt);

                let WorkerScriptLoadOrigin {
                    referrer_url,
                    referrer_policy,
                    pipeline_id,
                } = worker_load_origin;

                #[cfg(feature = "devtools")]
                let debugger_global = DebuggerGlobalScope::new_if_needed(
                    cx,
                    pipeline_id,
                    &init.to_devtools_sender,
                    &init.from_devtools_sender,
                    &init.mem_profiler_chan,
                    &init.time_profiler_chan,
                    &init.script_to_constellation_chan,
                    &init.script_to_embedder_chan,
                    &init.resource_threads,
                    &init.storage_threads,
                    #[cfg(feature = "webgpu")]
                    &Arc::new(IdentityHub::default()),
                );

                // Service workers are time limited
                // https://w3c.github.io/ServiceWorker/#service-worker-lifetime
                let sw_lifetime_timeout = pref!(dom_serviceworker_timeout_seconds) as u64;
                let time_out_port = after(Duration::new(sw_lifetime_timeout, 0));

                #[cfg(feature = "devtools")]
                let devtools_mpsc_port =
                    devtools_receiver.map(|receiver| receiver.route_preserving_errors());
                #[cfg(not(feature = "devtools"))]
                let devtools_mpsc_port = None;
                #[cfg(feature = "devtools")]
                let debugger_global_for_scope = debugger_global.as_deref();
                #[cfg(not(feature = "devtools"))]
                let debugger_global_for_scope: Option<&WorkerDebuggerGlobalScope> = None;

                let resource_threads_sender = init.resource_threads.sender();
                #[cfg(feature = "devtools")]
                let devtools_enabled = init.to_devtools_sender.is_some();
                let service_worker_global_scope = ServiceWorkerGlobalScope::new(
                    init,
                    script_url.clone(),
                    devtools_mpsc_port,
                    runtime,
                    own_sender,
                    receiver,
                    time_out_port,
                    swmanager_sender,
                    scope_url,
                    registration_id,
                    control_receiver,
                    closing,
                    font_context,
                    debugger_global_for_scope,
                    worker_id,
                    cx,
                );

                let worker_global_scope = service_worker_global_scope.upcast::<WorkerGlobalScope>();
                let global_scope = service_worker_global_scope.upcast::<GlobalScope>();

                #[cfg(feature = "devtools")]
                if devtools_enabled && let Some(debugger_global) = &debugger_global {
                    debugger_global.fire_add_debuggee(
                        cx,
                        global_scope,
                        pipeline_id,
                        Some(worker_global_scope.worker_id()),
                    );
                }

                let referrer = referrer_url
                    .map(Referrer::ReferrerUrl)
                    .unwrap_or_else(|| global_scope.get_referrer());

                let request = RequestBuilder::new(
                    None,
                    UrlWithBlobClaim::for_url(script_url)
                        .expect("blob URLs are rejected during registration"),
                    referrer,
                )
                .destination(Destination::ServiceWorker)
                // Spec: service worker script fetches use service-workers mode
                // "none" — they are never intercepted. Load-bearing beyond
                // spec-fidelity: without it a respawned worker's own script
                // load self-intercepts and deadlocks (the worker is active but
                // still booting, so the fetch forwards to itself).
                .service_workers_mode(net_traits::request::ServiceWorkersMode::None)
                .credentials_mode(CredentialsMode::Include)
                .parser_metadata(ParserMetadata::NotParserInserted)
                .use_url_credentials(true)
                .pipeline_id(Some(pipeline_id))
                .referrer_policy(referrer_policy)
                // TODO: Use policy container from ScopeThings
                .policy_container(global_scope.policy_container())
                .origin(origin);

                let (url, source) = match load_whole_resource(
                    request,
                    &resource_threads_sender,
                    service_worker_global_scope.upcast(),
                    &ServiceWorkerCspProcessor {},
                    cx,
                ) {
                    Err(_) => {
                        error!("error loading script {}", serialized_worker_url);
                        worker_global_scope.clear_js_runtime();
                        return;
                    },
                    Ok((metadata, bytes, _)) => (metadata.final_url, bytes),
                };

                unsafe {
                    // Handle interrupt requests
                    JS_AddInterruptCallback(cx.raw_cx(), Some(interrupt_callback));
                }

                {
                    // TODO: use AutoWorkerReset as in dedicated worker?
                    let mut realm = enter_auto_realm(cx, worker_global_scope);
                    let mut realm = realm.current_realm();
                    define_all_exposed_interfaces(&mut realm, global_scope);

                    let script = global_scope.create_a_classic_script(
                        &mut realm,
                        String::from_utf8_lossy(&source),
                        url,
                        ScriptOptions::External,
                        ScriptFetchOptions::default_classic_script(),
                        Some(IntroductionType::WORKER),
                        1,
                    );
                    _ = global_scope.run_a_classic_script(
                        &mut realm,
                        script,
                        RethrowErrors::No,
                        None, // return_value
                    );
                    // Spec ordering: the install event fires before activate.
                    // Deviation: activation is not yet gated on the install
                    // event's waitUntil promises settling — the ExtendableEvent
                    // promise-tracking needed for that is follow-up work — but
                    // install handlers (the core SW caching use case) now run
                    // in the correct order.
                    service_worker_global_scope.dispatch_install(&mut realm);
                    // The activate event is NOT dispatched here: it fires when
                    // activation actually completes (manager sends
                    // DispatchActivate), which is what cache-cleanup ordering
                    // in real PWAs depends on.
                }

                let reporter_name = format!("service-worker-reporter-{}", random::<u64>());
                global_scope.mem_profiler_chan().run_with_memory_reporting(
                    || {
                        // Step 18, Run the responsible event loop specified
                        // by inside settings until it is destroyed.
                        // The worker processing model remains on this step
                        // until the event loop is destroyed,
                        // which happens after the closing flag is set to true,
                        // or until the worker has run beyond its allocated time.
                        while !worker_global_scope.is_closing() &&
                            !service_worker_global_scope.has_timed_out()
                        {
                            run_worker_event_loop(&*service_worker_global_scope, None, cx);
                        }
                    },
                    reporter_name,
                    script_event_loop_sender,
                    CommonScriptMsg::CollectReports,
                );

                global_scope.tear_down();
                worker_global_scope.clear_js_runtime();
            })
            .expect("Thread spawning failed")
    }

    #[expect(unsafe_code)]
    fn handle_mixed_message(&self, msg: MixedMessage, cx: &mut JSContext) -> bool {
        match msg {
            #[cfg(feature = "devtools")]
            MixedMessage::Devtools(msg) => self
                .upcast::<WorkerGlobalScope>()
                .handle_devtools_message(msg, cx),
            MixedMessage::ServiceWorker(msg) => {
                self.handle_script_event(msg, cx);
            },
            MixedMessage::Control(ServiceWorkerControlMsg::Exit) => {
                return false;
            },
            MixedMessage::Timer => {},
        }
        true
    }

    fn has_timed_out(&self) -> bool {
        // TODO: https://w3c.github.io/ServiceWorker/#service-worker-lifetime
        false
    }

    #[expect(unsafe_code)]
    fn handle_script_event(&self, msg: ServiceWorkerScriptMsg, cx: &mut JSContext) {
        use self::ServiceWorkerScriptMsg::*;

        match msg {
            CommonWorker(WorkerScriptMsg::DOMMessage(msg)) => {
                let scope = self.upcast::<WorkerGlobalScope>();
                let target = self.upcast();

                let mut realm = enter_auto_realm(cx, scope);
                let cx = &mut realm.current_realm();

                rooted!(&in(cx) let mut message = UndefinedValue());
                let client = Client::new(
                    cx,
                    scope.upcast(),
                    self.swmanager_sender.clone(),
                    self.scope_url.clone(),
                    FrameType::None,
                    self.worker_id,
                );
                if let Ok(ports) =
                    structuredclone::read(cx, scope.upcast(), *msg.data, message.handle_mut())
                {
                    ExtendableMessageEvent::dispatch_jsval(
                        cx,
                        target,
                        scope.upcast(),
                        message.handle(),
                        Some(&ClientOrServiceWorkerOrMessagePort::Client(client)),
                        ports,
                    );
                } else {
                    ExtendableMessageEvent::dispatch_error(cx, target, scope.upcast());
                }
            },
            CommonWorker(WorkerScriptMsg::Common(msg)) => {
                self.upcast::<WorkerGlobalScope>().process_event(msg, cx);
            },
            Response(mediator) => {
                // Dispatch a real FetchEvent for the intercepted load.
                // The request is populated with the real method, headers,
                // mode, destination, and materialized body from the mediator.
                let request = Request::new(cx, self.upcast(), None, mediator.load_url.clone(), None);
                if let Ok(method) = http::Method::from_bytes(mediator.method.as_bytes()) {
                    request.override_method_and_headers(cx, method, mediator.headers.clone());
                }
                request.override_mode_and_destination(mediator.mode.clone(), mediator.destination);
                if !mediator.body.is_empty() {
                    request.override_body(cx, mediator.body.clone());
                }
                let request_dom = Dom::from_ref(&*request);
                let event = FetchEvent::new(
                    cx,
                    self,
                    Atom::from("fetch"),
                    false,
                    false,
                    &request_dom,
                    DOMString::new(),
                    DOMString::new(),
                    false,
                );
                (*event).upcast::<Event>().dispatch(cx, self.upcast(), false);
                // Consume respondWith: if the handler stored a value, wrap it
                // as a promise and chain the response extraction through
                // native handlers — the mediator channel is answered whenever
                // the promise settles. Anything else falls back to network.
                match event.respond_with_value() {
                    Some(val) if val.is_object() => {
                        rooted!(&in(cx) let obj = val.to_object());
                        // The respondWith argument is awaited per spec — it is
                        // usually a promise, but a direct Response (or any
                        // non-promise value) resolves immediately. A Response
                        // object is never a promise, so discriminate by trying
                        // the direct extraction first.
                        if unsafe { root_from_object_static::<crate::dom::fetch::response::Response>(obj.get()) }.is_ok() {
                            handle_respond_with_value(cx, obj.handle(), &mediator.response_chan);
                        } else if !unsafe { IsPromiseObject(obj.handle().into()) } {
                            // respondWith accepts any value — non-promise,
                            // non-Response objects resolve immediately and
                            // fall back like any other non-Response resolution.
                            // new_with_js_promise asserts promise-ness and
                            // crashed the process on real-world workers.
                            handle_respond_with_value(cx, obj.handle(), &mediator.response_chan);
                        } else {
                            let promise = Promise::new_with_js_promise(cx, obj.handle());
                            let global = self.upcast::<GlobalScope>();
                            let handler = PromiseNativeHandler::new(
                                cx,
                                global,
                                Some(Box::new(RespondWithFulfillmentHandler {
                                    chan: mediator.response_chan.clone(),
                                })),
                                Some(Box::new(RespondWithRejectionHandler {
                                    chan: mediator.response_chan,
                                })),
                            );
                            let mut realm = CurrentRealm::assert(cx);
                            promise.append_native_handler(&mut realm, &handler);
                        }
                    },
                    _ => {
                        let _ = mediator.response_chan.send(None);
                    },
                }
            },
            WakeUp => {},
            DispatchActivate => {
                let scope = self.upcast::<WorkerGlobalScope>();
                let mut realm = enter_auto_realm(cx, scope);
                let mut realm = realm.current_realm();
                self.dispatch_activate(&mut realm);
            },
            SetNetworkOnlineState(online) => {
                self.upcast::<WorkerGlobalScope>()
                    .set_network_online_state(online);
            },
        }
    }

    pub(crate) fn event_loop_sender(&self) -> ScriptEventLoopSender {
        ScriptEventLoopSender::ServiceWorker(self.own_sender.clone())
    }

    pub(crate) fn scope_url(&self) -> ServoUrl {
        self.scope_url.clone()
    }

    fn dispatch_activate(&self, cx: &mut CurrentRealm) {
        let event = ExtendableEvent::new(cx, self, atom!("activate"), false, false);
        let event = (*event).upcast::<Event>();
        event.dispatch(cx, self.upcast(), false);
    }

    #[expect(unsafe_code)]
    fn dispatch_install(&self, cx: &mut CurrentRealm) {
        let event = ExtendableEvent::new(cx, self, Atom::from("install"), false, false);
        let event_val = event.clone();
        {
            let ev = (*event).upcast::<Event>();
            ev.dispatch(cx, self.upcast(), false);
        }

        // <https://w3c.github.io/ServiceWorker/#wait-until-method>
        // The install event's extended lifetime: installation must not
        // complete until every promise passed to waitUntil has settled.
        // Without this, activation raced cache population — the canonical
        // install-time addAll pattern could lose its writes.
        let promise_values = event_val.borrow_extended_promises();
        let total = promise_values.len();
        let state = std::rc::Rc::new(InstallSettleState {
            settled: std::cell::Cell::new(0),
            failed: std::cell::Cell::new(false),
        });
        let worker_id = self.worker_id;
        for heap in promise_values.iter() {
            // Read the value out of the live (GC-traced) Heap cell and root it
            // before any operation that can allocate. Copying bare JSVals out
            // of these cells ahead of time untraces them: a compacting GC in
            // between can move the promise object, leaving a dangling pointer
            // that crashes inside SpiderMonkey or silently never settles.
            rooted!(&in(cx) let mut val = UndefinedValue());
            val.set(heap.get());
            if !val.is_object() {
                // Non-promise values resolve immediately per spec's wrapping.
                state.settled.set(state.settled.get() + 1);
                continue;
            }
            rooted!(&in(cx) let obj = val.to_object());
            // waitUntil accepts any value per spec — non-promise objects
            // (thenables, plain objects) resolve immediately. Discriminate
            // rather than assert: new_with_js_promise asserts IsPromiseObject
            // and crashed the whole process on real-world service workers
            // (open.spotify.com) that pass non-promise objects.
            if !unsafe { IsPromiseObject(obj.handle().into()) } {
                state.settled.set(state.settled.get() + 1);
                continue;
            }
            let promise = Promise::new_with_js_promise(cx, obj.handle());
            let global = self.upcast::<GlobalScope>();
            let handler = PromiseNativeHandler::new(
                cx,
                global,
                Some(Box::new(InstallSettleHandler {
                    state: state.clone(),
                    total,
                    worker_id,
                    swmanager_sender: self.swmanager_sender.clone(),
                    rejected: false,
                })),
                Some(Box::new(InstallSettleHandler {
                    state: state.clone(),
                    total,
                    worker_id,
                    swmanager_sender: self.swmanager_sender.clone(),
                    rejected: true,
                })),
            );
            let mut realm = CurrentRealm::assert(cx);
            promise.append_native_handler(&mut realm, &handler);
        }
        // Zero-promise installs (or all-immediate values) settle synchronously.
        if state.settled.get() == total {
            let _ = self
                .swmanager_sender
                .send(ServiceWorkerMsg::InstallEventSettled(worker_id));
        }
    }
}

/// Settlement handler for install-event waitUntil promises. Counts each
/// settlement; when every promise the event collected has settled, signals
/// the manager that the install event's extended lifetime is over. Rejection
/// currently only marks state (install-failure semantics are follow-up —
/// the completion ordering is the correctness fix).
struct InstallSettleState {
    settled: std::cell::Cell<usize>,
    failed: std::cell::Cell<bool>,
}

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct InstallSettleHandler {
    #[no_trace]
    #[ignore_malloc_size_of = "Rc is not measurable"]
    state: std::rc::Rc<InstallSettleState>,
    total: usize,
    #[no_trace]
    #[ignore_malloc_size_of = "ids are not measurable"]
    worker_id: ServiceWorkerId,
    #[no_trace]
    #[ignore_malloc_size_of = "channel"]
    swmanager_sender: GenericSender<ServiceWorkerMsg>,
    rejected: bool,
}

impl Callback for InstallSettleHandler {
    fn callback(&self, _cx: &mut CurrentRealm, _v: js::rust::HandleValue) {
        let settled = self.state.settled.get() + 1;
        self.state.settled.set(settled);
        if self.rejected {
            self.state.failed.set(true);
        }
        if settled == self.total {
            let _ = self
                .swmanager_sender
                .send(ServiceWorkerMsg::InstallEventSettled(self.worker_id));
        }
    }
}

#[expect(unsafe_code)]
unsafe extern "C" fn interrupt_callback(cx: *mut RawJSContext) -> bool {
    // SAFETY: it is safe to construct a JSContext from engine hook.
    let mut cx = unsafe { JSContext::from_ptr(std::ptr::NonNull::new(cx).unwrap()) };
    let mut realm = CurrentRealm::assert(&mut cx);

    let global = GlobalScope::from_current_realm(&mut realm);
    let worker =
        DomRoot::downcast::<WorkerGlobalScope>(global).expect("global is not a worker scope");
    assert!(worker.is::<ServiceWorkerGlobalScope>());

    // A false response causes the script to terminate
    !worker.is_closing()
}

impl ServiceWorkerGlobalScopeMethods<crate::DomTypeHolder> for ServiceWorkerGlobalScope {
    /// <https://w3c.github.io/ServiceWorker/#dom-serviceworkerglobalscope-registration>
    fn Registration(&self, cx: &mut JSContext) -> DomRoot<ServiceWorkerRegistration> {
        // > The registration getter steps are to return the result of
        // > getting the service worker registration object representing
        // > this's service worker's containing service worker registration
        // > in this's relevant settings object.
        let scope_url = self.scope_url();
        self.upcast::<GlobalScope>().get_serviceworker_registration(
            cx,
            &scope_url, // Pass in dummy value as `script_url` which is actually unused
            &scope_url,
            self.registration_id,
            None,
            None,
            None,
        )
    }

    /// <https://cookiestore.spec.whatwg.org/#ServiceWorkerGlobalScope>
    fn CookieStore(&self, cx: &mut JSContext) -> DomRoot<CookieStore> {
        self.cookie_store
            .or_init(|| CookieStore::new(cx, self.upcast::<GlobalScope>()))
    }

    // https://cookiestore.spec.whatwg.org/#dom-serviceworkerglobalscope-oncookiechange
    event_handler!(cookiechange, GetOncookiechange, SetOncookiechange);

    /// <https://w3c.github.io/ServiceWorker/#service-worker-global-scope-skipwaiting>
    fn SkipWaiting(&self, cx: &mut JSContext) -> RootedPromise {
        let realm = &mut js::realm::CurrentRealm::assert(cx);
        let promise = Promise::new_in_realm(realm);
        // Fire-and-forget into the manager: activation is retried bypassing
        // the no-controlled-clients wait. Deviation from spec: the promise
        // resolves immediately rather than after activation completes —
        // wiring the completion signal back is follow-up work; the dominant
        // real-world usage (fire-and-forget in the install handler) is
        // unaffected.
        let _ = self
            .swmanager_sender
            .send(ServiceWorkerMsg::SkipWaiting(self.scope_url.clone()));
        promise.resolve_native(cx, &());
        promise
    }

    // https://w3c.github.io/ServiceWorker/#dom-serviceworkerglobalscope-onmessage
    event_handler!(message, GetOnmessage, SetOnmessage);

    // https://w3c.github.io/ServiceWorker/#dom-serviceworkerglobalscope-onmessageerror
    event_handler!(messageerror, GetOnmessageerror, SetOnmessageerror);
}

/// Fulfilled handler for the respondWith promise: extracts status, headers
/// and (asynchronously) body from the resolved Response and answers the
/// resource-load mediator. Rejection or a non-Response resolution falls back
/// to the network (spec would synthesize a network error — documented
/// first-cut deviation).
#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct RespondWithFulfillmentHandler {
    #[no_trace]
    #[ignore_malloc_size_of = "channel"]
    chan: GenericCallback<Option<CustomResponse>>,
}

#[expect(unsafe_code)]
impl Callback for RespondWithFulfillmentHandler {
    fn callback(&self, cx: &mut CurrentRealm, v: HandleValue) {
        if !v.get().is_object() {
            let _ = self.chan.send(None);
            return;
        }
        rooted!(&in(cx) let obj = v.get().to_object());
        handle_respond_with_value(cx.deref_mut(), obj.handle(), &self.chan);
    }
}

/// Shared extraction for a resolved respondWith object (either the direct
/// argument or a promise's resolution value): if it is a Response, chain the
/// asynchronous body consumption and answer the mediator when the bytes
/// arrive; anything else falls back to the network.
#[expect(unsafe_code)]
fn handle_respond_with_value(
    cx: &mut JSContext,
    obj: js::rust::HandleObject,
    chan: &GenericCallback<Option<CustomResponse>>,
) {
    let Ok(response) = (unsafe { root_from_object_static::<crate::dom::fetch::response::Response>(obj.get()) }) else {
        let _ = chan.send(None);
        return;
    };
    let status = response.status_snapshot();
    let headers = response.headers_snapshot(cx);
    // The body lives in a stream — consume it asynchronously and answer
    // the mediator when the bytes arrive.
    let body_promise = consume_body(cx, &*response, BodyType::Bytes);
    let global = response.global();
    let handler = PromiseNativeHandler::new(
        cx,
        &global,
        Some(Box::new(RespondWithBodyHandler {
            chan: chan.clone(),
            status,
            headers,
        })),
        Some(Box::new(RespondWithRejectionHandler { chan: chan.clone() })),
    );
    let mut realm = CurrentRealm::assert(cx);
    body_promise.append_native_handler(&mut realm, &handler);
}

/// Fulfilled handler for the body-consumption promise: the resolution value
/// is a Uint8Array (BodyType::Bytes — byte-fidelity for binary bodies).
#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct RespondWithBodyHandler {
    #[no_trace]
    #[ignore_malloc_size_of = "channel"]
    chan: GenericCallback<Option<CustomResponse>>,
    #[no_trace]
    #[ignore_malloc_size_of = "status"]
    status: HttpStatus,
    #[no_trace]
    #[ignore_malloc_size_of = "headers"]
    headers: http::HeaderMap,
}

#[expect(unsafe_code)]
impl Callback for RespondWithBodyHandler {
    fn callback(&self, cx: &mut CurrentRealm, v: HandleValue) {
        let body = if v.get().is_object() {
            rooted!(&in(cx) let obj = v.get().to_object());
            match TypedArray::<ArrayBufferViewU8, *mut js::jsapi::JSObject>::from(obj.get()) {
                Ok(view) => {
                    auto_root!(&in(cx) let view = view);
                    view.to_vec().unwrap_or_default()
                },
                Err(_) => vec![],
            }
        } else {
            vec![]
        };
        let _ = self.chan.send(Some(CustomResponse::new(
            self.headers.clone(),
            (self.status.code(), String::from_utf8_lossy(self.status.message()).into_owned()),
            body,
        )));
    }
}

/// Shared rejection path: any failure in the respondWith chain falls back to
/// the network.
#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct RespondWithRejectionHandler {
    #[no_trace]
    #[ignore_malloc_size_of = "channel"]
    chan: GenericCallback<Option<CustomResponse>>,
}

impl Callback for RespondWithRejectionHandler {
    fn callback(&self, _cx: &mut CurrentRealm, _v: HandleValue) {
        let _ = self.chan.send(None);
    }
}

impl HasOrigin for ServiceWorkerGlobalScope {
    fn origin(&self) -> MutableOrigin {
        self.upcast::<WorkerGlobalScope>().origin()
    }
}
