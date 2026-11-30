/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::RefCell;
use std::rc::Rc;
use std::str::FromStr;

use data_url::mime::Mime;
use dom_struct::dom_struct;
use embedder_traits::{ClipboardPayload, EmbedderMsg};
use js::context::JSContext;
use js::realm::CurrentRealm;
use js::rust::HandleValue as SafeHandleValue;
use script_bindings::reflector::reflect_dom_object;
use servo_constellation_traits::BlobImpl;

use super::clipboarditem::{ClipboardItem, Representation};
use crate::dom::bindings::codegen::Bindings::ClipboardBinding::{
    ClipboardMethods, ClipboardUnsanitizedFormats, PresentationStyle,
};
use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
use crate::dom::bindings::conversions::{
    ConversionResult, FromJSValConvertible, StringificationBehavior,
};
use crate::dom::bindings::error::Error;
use crate::dom::bindings::refcounted::TrustedPromise;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::blob::Blob;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;
use crate::dom::promise::{Promise, RootedPromise, TracedPromise};
use crate::dom::promisenativehandler::{Callback, PromiseNativeHandler};
use crate::dom::window::Window;
use crate::realms::enter_auto_realm;
use crate::routed_promise::{RoutedPromiseListener, callback_promise};

/// The fulfillment handler for the reacting to representationDataPromise part of
/// <https://w3c.github.io/clipboard-apis/#dom-clipboard-readtext>.
#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct RepresentationDataPromiseFulfillmentHandler {
    promise: TracedPromise,
}

impl js::gc::Rootable for RepresentationDataPromiseFulfillmentHandler {}

impl Callback for RepresentationDataPromiseFulfillmentHandler {
    /// The fulfillment case of Step 3.4.1.1.4.3 of
    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-readtext>.
    fn callback(&self, cx: &mut CurrentRealm, v: SafeHandleValue) {
        self.promise.resolve(cx, v);
    }
}

/// The rejection handler for the reacting to representationDataPromise part of
/// <https://w3c.github.io/clipboard-apis/#dom-clipboard-readtext>.
#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct RepresentationDataPromiseRejectionHandler {
    promise: TracedPromise,
}

impl js::gc::Rootable for RepresentationDataPromiseRejectionHandler {}

impl Callback for RepresentationDataPromiseRejectionHandler {
    /// The rejection case of Step 3.4.1.1.4.3 of
    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-readtext>.
    fn callback(&self, cx: &mut CurrentRealm, _v: SafeHandleValue) {
        self.promise.reject_error(cx, Error::NotFound(None));
    }
}

struct PendingClipboardWrite {
    remaining: usize,
    settled: bool,
    payloads: Vec<ClipboardPayload>,
}

#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct WriteRepresentationFulfillmentHandler {
    clipboard: DomRoot<Clipboard>,
    promise: TracedPromise,
    mime_essence: String,
    #[no_trace]
    #[ignore_malloc_size_of = "Rc"]
    state: Rc<RefCell<PendingClipboardWrite>>,
}

impl js::gc::Rootable for WriteRepresentationFulfillmentHandler {}

impl Callback for WriteRepresentationFulfillmentHandler {
    fn callback(&self, cx: &mut CurrentRealm, v: SafeHandleValue) {
        if self.state.borrow().settled {
            return;
        }

        let payload = if v.get().is_string() {
            if self.mime_essence == "image/png" {
                self.state.borrow_mut().settled = true;
                self.promise
                    .reject_error(cx, Error::Type(c"image/png representation must be a Blob".to_owned()));
                return;
            }
            let Ok(ConversionResult::Success(s)) =
                DOMString::from_jsval(cx, v, StringificationBehavior::Default)
            else {
                self.state.borrow_mut().settled = true;
                self.promise.reject_error(cx, Error::Data(None));
                return;
            };
            let text = s.to_string();
            if self.mime_essence == "text/html" {
                ClipboardPayload::Html {
                    html: text,
                    alt_text: None,
                }
            } else {
                ClipboardPayload::Text(text)
            }
        } else if let Ok(ConversionResult::Success(blob)) = DomRoot::<Blob>::from_jsval(cx, v, ()) {
            let Ok(bytes) = blob.get_bytes() else {
                self.state.borrow_mut().settled = true;
                self.promise.reject_error(cx, Error::Data(None));
                return;
            };
            match self.mime_essence.as_str() {
                "text/plain" => {
                    ClipboardPayload::Text(String::from_utf8_lossy(&bytes).into_owned())
                },
                "text/html" => ClipboardPayload::Html {
                    html: String::from_utf8_lossy(&bytes).into_owned(),
                    alt_text: None,
                },
                "image/png" => ClipboardPayload::ImagePng(bytes),
                _ => {
                    self.state.borrow_mut().settled = true;
                    self.promise.reject_error(cx, Error::NotAllowed(None));
                    return;
                },
            }
        } else {
            self.state.borrow_mut().settled = true;
            self.promise.reject_error(cx, Error::Data(None));
            return;
        };

        let ready_payloads = {
            let mut state = self.state.borrow_mut();
            if state.settled {
                return;
            }
            state.payloads.push(payload);
            state.remaining = state.remaining.saturating_sub(1);
            if state.remaining == 0 {
                state.settled = true;
                Some(std::mem::take(&mut state.payloads))
            } else {
                None
            }
        };

        if let Some(payloads) = ready_payloads {
            let global = self.promise.global();
            let window = global.as_window();
            let rooted = self.promise.root(cx);
            let callback = callback_promise(
                &rooted,
                &*self.clipboard,
                global.task_manager().clipboard_task_source(),
            );
            window.send_to_embedder(EmbedderMsg::SetClipboardItems(
                window.webview_id(),
                payloads,
                callback,
            ));
        }
    }
}

#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct WriteRepresentationRejectionHandler {
    promise: TracedPromise,
    #[no_trace]
    #[ignore_malloc_size_of = "Rc"]
    state: Rc<RefCell<PendingClipboardWrite>>,
}

impl js::gc::Rootable for WriteRepresentationRejectionHandler {}

impl Callback for WriteRepresentationRejectionHandler {
    fn callback(&self, cx: &mut CurrentRealm, _v: SafeHandleValue) {
        let should_reject = {
            let mut state = self.state.borrow_mut();
            if state.settled {
                false
            } else {
                state.settled = true;
                true
            }
        };
        if should_reject {
            self.promise.reject_error(cx, Error::NotAllowed(None));
        }
    }
}

#[dom_struct]
pub(crate) struct Clipboard {
    event_target: EventTarget,
}

impl Clipboard {
    fn new_inherited() -> Clipboard {
        Clipboard {
            event_target: EventTarget::new_inherited(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Clipboard> {
        reflect_dom_object(cx, Box::new(Clipboard::new_inherited()), global)
    }

    fn has_clipboard_access(window: &Window) -> bool {
        let document = window.Document();
        document.is_fully_active() &&
            document.focus_handler().has_focus() &&
            window.has_transient_activation()
    }
}

impl ClipboardMethods<crate::DomTypeHolder> for Clipboard {
    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-read>
    fn Read(
        &self,
        realm: &mut CurrentRealm,
        _formats: &ClipboardUnsanitizedFormats,
    ) -> RootedPromise {
        let global = self.global();
        let p = Promise::new_in_realm(realm);

        let window = global.as_window();
        if !Self::has_clipboard_access(window) {
            p.reject_error(realm, Error::NotAllowed(None));
            return p;
        }
        let callback = callback_promise(&p, self, global.task_manager().clipboard_task_source());
        window.send_to_embedder(EmbedderMsg::GetClipboardItems(
            window.webview_id(),
            callback,
        ));

        p
    }

    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-readtext>
    fn ReadText(&self, realm: &mut CurrentRealm) -> RootedPromise {
        // Step 1 Let realm be this's relevant realm.
        let global = self.global();

        // Step 2 Let p be a new promise in realm.
        let p = Promise::new_in_realm(realm);

        // Step 3.3 Let data be a copy of the system clipboard data.
        let window = global.as_window();
        let callback = callback_promise(&p, self, global.task_manager().clipboard_task_source());
        window.send_to_embedder(EmbedderMsg::GetClipboardText(window.webview_id(), callback));

        p
    }

    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-write>
    fn Write(&self, realm: &mut CurrentRealm, data: Vec<DomRoot<ClipboardItem>>) -> RootedPromise {
        let global = self.global();
        let p = Promise::new_in_realm(realm);
        let window = global.as_window();

        if !Self::has_clipboard_access(window) {
            p.reject_error(realm, Error::NotAllowed(None));
            return p;
        }

        if data.len() > 1 {
            p.reject_error(realm, Error::NotAllowed(None));
            return p;
        }

        if data.is_empty() {
            let callback =
                callback_promise(&p, self, global.task_manager().clipboard_task_source());
            window.send_to_embedder(EmbedderMsg::SetClipboardItems(
                window.webview_id(),
                Vec::new(),
                callback,
            ));
            return p;
        }

        let mut entries = Vec::new();
        for (mime_type, is_custom, data_promise) in data[0].representation_entries(realm) {
            if is_custom || !ClipboardItem::is_supported_mime_type(&mime_type) {
                p.reject_error(realm, Error::NotAllowed(None));
                return p;
            }
            let essence = format!("{}/{}", mime_type.type_, mime_type.subtype);
            entries.push((essence, data_promise));
        }

        if entries.is_empty() {
            let callback =
                callback_promise(&p, self, global.task_manager().clipboard_task_source());
            window.send_to_embedder(EmbedderMsg::SetClipboardItems(
                window.webview_id(),
                Vec::new(),
                callback,
            ));
            return p;
        }

        let state = Rc::new(RefCell::new(PendingClipboardWrite {
            remaining: entries.len(),
            settled: false,
            payloads: Vec::with_capacity(entries.len()),
        }));

        for (mime_essence, data_promise) in entries {
            rooted!(&in(realm) let mut fulfillment_handler = Some(WriteRepresentationFulfillmentHandler {
                clipboard: DomRoot::from_ref(self),
                promise: p.to_traced(),
                mime_essence,
                state: Rc::clone(&state),
            }));
            rooted!(&in(realm) let mut rejection_handler = Some(WriteRepresentationRejectionHandler {
                promise: p.to_traced(),
                state: Rc::clone(&state),
            }));
            let handler = PromiseNativeHandler::new(
                realm,
                &global,
                fulfillment_handler
                    .take()
                    .map(|handler| Box::new(handler) as Box<dyn Callback>),
                rejection_handler
                    .take()
                    .map(|handler| Box::new(handler) as Box<dyn Callback>),
            );
            data_promise.append_native_handler(realm, &handler);
        }

        p
    }

    /// <https://w3c.github.io/clipboard-apis/#dom-clipboard-writetext>
    fn WriteText(&self, realm: &mut CurrentRealm, data: DOMString) -> RootedPromise {
        // Step 1 Let realm be this's relevant realm.
        let global = self.global();
        // Step 2 Let p be a new promise in realm.
        let p = Promise::new_in_realm(realm);

        let trusted_promise = TrustedPromise::from(&p);
        let bytes = Vec::from(data);

        // Step 3.3 Queue a global task on the clipboard task source,
        // given realm’s global object, to perform the below steps:
        global.task_manager().clipboard_task_source().queue(
            task!(write_to_system_clipboard: move |cx| {
                let promise = trusted_promise.root(cx);
                let global = promise.global();

                let mut item_list = Vec::new();
                let text_blob = Blob::new(
                    cx,
                    &global,
                    BlobImpl::new_from_bytes(bytes, "text/plain;charset=utf-8".into()),
                );
                item_list.push(text_blob);

                let option = PresentationStyle::Unspecified;
                write_blobs_and_option_to_the_clipboard(global.as_window(), item_list, option);

                promise.resolve_native(cx, &());
            }),
        );

        p
    }
}

impl RoutedPromiseListener<crate::DomTypeHolder, Result<(), String>> for Clipboard {
    fn handle_response(
        &self,
        cx: &mut js::context::JSContext,
        response: Result<(), String>,
        promise: &RootedPromise,
    ) {
        match response {
            Ok(()) => promise.resolve_native(cx, &()),
            Err(_) => promise.reject_error(cx, Error::Data(None)),
        }
    }
}

impl RoutedPromiseListener<crate::DomTypeHolder, Result<Vec<ClipboardPayload>, String>>
    for Clipboard
{
    fn handle_response(
        &self,
        cx: &mut js::context::JSContext,
        response: Result<Vec<ClipboardPayload>, String>,
        promise: &RootedPromise,
    ) {
        let global = self.global();
        let payloads = match response {
            Ok(payloads) => payloads,
            Err(_) => {
                promise.reject_error(cx, Error::NotAllowed(None));
                return;
            },
        };

        if payloads.is_empty() {
            promise.resolve_native(cx, &Vec::<DomRoot<ClipboardItem>>::new());
            return;
        }

        let window = global.as_window();
        let clipboard_item = ClipboardItem::new(cx, window, None);
        for payload in payloads {
            let (mime_str, bytes) = match payload {
                ClipboardPayload::Text(text) => ("text/plain", text.into_bytes()),
                ClipboardPayload::Html { html, .. } => ("text/html", html.into_bytes()),
                ClipboardPayload::ImagePng(bytes) => ("image/png", bytes),
            };
            let mime_type = Mime::from_str(mime_str).unwrap();
            let blob = Blob::new(cx, &global, BlobImpl::new_from_bytes(bytes, mime_str.into()));
            let data_promise = Promise::new_resolved(cx, &global, &blob);
            clipboard_item.push_representation(cx, mime_type, false, data_promise.to_traced());
        }

        promise.resolve_native(cx, &vec![clipboard_item]);
    }
}

impl RoutedPromiseListener<crate::DomTypeHolder, Result<String, String>> for Clipboard {
    fn handle_response(
        &self,
        cx: &mut js::context::JSContext,
        response: Result<String, String>,
        promise: &RootedPromise,
    ) {
        let global = self.global();
        let text = response.unwrap_or_default();

        let mime_type = Mime::from_str("text/plain").unwrap();
        rooted!(&in(cx) let representation = Representation {
            mime_type,
            is_custom: false,
            data: Promise::new_resolved(cx, &global, DOMString::from(text)).to_traced(),
        });

        rooted!(&in(cx) let mut fulfillment_handler = Some(RepresentationDataPromiseFulfillmentHandler {
            promise: promise.to_traced(),
        }));
        rooted!(&in(cx) let mut rejection_handler = Some(RepresentationDataPromiseRejectionHandler {
            promise: promise.to_traced(),
        }));
        let handler = PromiseNativeHandler::new(
            cx,
            &global,
            fulfillment_handler
                .take()
                .map(|handler| Box::new(handler) as Box<dyn Callback>),
            rejection_handler
                .take()
                .map(|handler| Box::new(handler) as Box<dyn Callback>),
        );
        let mut realm = enter_auto_realm(cx, &*global);
        let cx = &mut realm.current_realm();
        representation.data.append_native_handler(cx, &handler);
    }
}

/// <https://w3c.github.io/clipboard-apis/#write-blobs-and-option-to-the-clipboard>
fn write_blobs_and_option_to_the_clipboard(
    window: &Window,
    items: Vec<DomRoot<Blob>>,
    _presentation_style: PresentationStyle,
) {
    for item in items {
        window.send_to_embedder(EmbedderMsg::SetClipboardText(
            window.webview_id(),
            String::from_utf8(
                item.get_bytes()
                    .expect("No bytes found for Blob created by caller"),
            )
            .expect("DOMString contained invalid bytes"),
        ));
    }
}
