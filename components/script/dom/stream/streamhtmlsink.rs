/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use html5ever::{local_name, ns};
use js::context::JSContext;
use js::rust::HandleValue as SafeHandleValue;
use script_bindings::cell::DomRefCell;

use crate::dom::bindings::codegen::UnionTypes::SanitizerOrSanitizerConfigOrSanitizerPresets;
use js::conversions::{ConversionResult, FromJSValConvertible};
use script_bindings::conversions::StringificationBehavior;
use script_bindings::inheritance::Castable;
use crate::dom::bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use crate::dom::node::node::NodeTraits;
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::documentfragment::DocumentFragment;
use crate::dom::element::Element;
use crate::dom::element::element::StreamInsertionKind;
use crate::dom::globalscope::GlobalScope;
use crate::dom::node::Node;
use crate::dom::promise::{Promise, RootedPromise};
use crate::dom::security::sanitizer::{Sanitizer, SanitizerMember};
use crate::dom::stream::countqueuingstrategy::extract_size_algorithm;
use crate::dom::stream::writablestream::{WritableStream, create_writable_stream};
use crate::dom::stream::writablestreamdefaultcontroller::UnderlyingSinkTypeRef;

/// The native underlying sink backing the WritableStream returned by the
/// streamHTML family of methods:
/// <https://html.spec.whatwg.org/multipage/#html-streaming-methods>
///
/// Owned by value inside the writable stream's controller; never exposed to
/// JS directly, so it is a plain traceable struct rather than a dom object.
///
/// Phase 1 implementation: chunks are buffered as text and the accumulated
/// markup is parsed and inserted at the tracked insertion point when the
/// stream closes. Progressive (per-write) insertion is a follow-up.
#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub(crate) struct StreamHTMLSink {
    /// Markup written so far.
    buffer: DomRefCell<DOMString>,
    /// The element providing context for the HTML fragment parser.
    context_element: Dom<Element>,
    /// The live parent into which parsed content is inserted.
    parent: Dom<Node>,
    /// The child of `parent` before which content is inserted, tracked at
    /// stream-creation time. None means content is appended.
    reference_child: Option<Dom<Node>>,
    /// Whether scripts are executed on insertion (Unsafe variants with runScripts).
    run_scripts: bool,
    /// Whether the markup is sanitized with the default safe configuration.
    safe: bool,
    /// The sanitizer resolved from the options at stream-creation time.
    sanitizer: Dom<crate::dom::security::sanitizer::Sanitizer>,
    /// Whether the stream has already produced its final insertion.
    closed: Cell<bool>,
    /// Whether the stream has errored; further writes and close reject.
    errored: Cell<bool>,
    /// Whether the buffered content has already been inserted once.
    flushed: Cell<bool>,
}

impl PartialEq for StreamHTMLSink {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl StreamHTMLSink {
    pub(crate) fn new(
        context_element: &Element,
        parent: &Node,
        reference_child: Option<&Node>,
        run_scripts: bool,
        safe: bool,
        sanitizer: &crate::dom::security::sanitizer::Sanitizer,
    ) -> Self {
        StreamHTMLSink {
            buffer: DomRefCell::new(DOMString::new()),
            context_element: Dom::from_ref(context_element),
            parent: Dom::from_ref(parent),
            reference_child: reference_child.map(Dom::from_ref),
            run_scripts,
            safe,
            sanitizer: Dom::from_ref(sanitizer),
            closed: Cell::new(false),
            errored: Cell::new(false),
            flushed: Cell::new(false),
        }
    }

    /// Whether the tracked reference child is still a child of the insertion
    /// parent (or there is no tracked reference to invalidate).
    fn reference_valid(&self) -> bool {
        match &self.reference_child {
            None => true,
            Some(reference) => reference
                .GetParentNode()
                .is_some_and(|parent| &*parent == &*self.parent),
        }
    }

    /// write step: append the chunk to the buffer.
    #[expect(unsafe_code)]
    pub(crate) fn write(
        &self,
        cx: &mut JSContext,
        chunk: SafeHandleValue,
        global: &GlobalScope,
    ) -> RootedPromise {
        if self.closed.get() {
            let promise = Promise::new(cx, global);
            promise.reject_error(cx, Error::Type(c"Stream is closed".to_owned()));
            return promise;
        }
        // Convert the chunk to a string first: conversion can run author
        // code (a chunk with a custom toString), and the reference validation
        // must observe any displacement that code performs.
        let converted = match DOMString::from_jsval(cx, chunk, StringificationBehavior::Default) {
            Ok(ConversionResult::Success(text)) => text,
            _ => {
                // The conversion failure (e.g. writing a Symbol) leaves a
                // pending exception on the context; clear it before rejecting
                // so error conversion does not double-fault.
                unsafe {
                    js::rust::wrappers2::JS_ClearPendingException(cx);
                }
                let promise = Promise::new(cx, global);
                promise.reject_error(
                    cx,
                    Error::Type(c"Cannot convert chunk to string".to_owned()),
                );
                return promise;
            },
        };
        if self.errored.get() {
            let promise = Promise::new(cx, global);
            promise.reject_error(cx, Error::HierarchyRequest(None));
            return promise;
        }
        // The stream errors with a "HierarchyRequestError" when the tracked
        // reference node has been removed from the insertion parent; the
        // check happens per write, not only at close.
        if !self.reference_valid() {
            self.errored.set(true);
            // Content written before the displacement would already have been
            // inserted in a progressive implementation; flush it now.
            let _ = self.flush(cx);
            let promise = Promise::new(cx, global);
            promise.reject_error(cx, Error::HierarchyRequest(None));
            return promise;
        }
        let mut buffer = self.buffer.borrow_mut();
        let mut accumulated = buffer.str().to_owned();
        accumulated.push_str(&converted.str());
        *buffer = DOMString::from(accumulated);
        Promise::new_resolved(cx, global, ())
    }

    /// Insert the buffered markup at the tracked insertion point, at most
    /// once. In a progressive implementation the written content would already
    /// have been inserted before any displacement; flushing on terminal events
    /// (close, write-time error) reproduces that end state for the buffered
    /// phase-1 model. A detached reference falls back to appending, matching
    /// the position the content would have occupied.
    fn flush(&self, cx: &mut JSContext) -> Fallible<()> {
        if self.flushed.get() {
            return Ok(());
        }
        self.flushed.set(true);
        let reference_detached = !self.reference_valid();
        let reference = if reference_detached {
            None
        } else {
            self.reference_child.as_deref()
        };
        let markup = self.buffer.borrow().clone();
        if markup.str().is_empty() {
            return Ok(());
        }
        let options = ResolvedSanitizerOptions {
            sanitizer: SanitizerOrSanitizerConfigOrSanitizerPresets::Sanitizer(
                DomRoot::from_ref(&*self.sanitizer),
            ),
        };
        Sanitizer::filter_and_pre_insert_html(
            cx,
            &self.parent,
            reference,
            &self.context_element,
            markup,
            &options,
            self.safe,
            self.run_scripts,
        )?;
        Ok(())
    }

    /// close step: parse the accumulated markup and insert it at the tracked
    /// insertion point.
    pub(crate) fn close(&self, cx: &mut JSContext, global: &GlobalScope) -> RootedPromise {
        let promise = Promise::new(cx, global);
        if self.closed.get() {
            promise.resolve_native(cx, &());
            return promise;
        }
        self.closed.set(true);

        if let Err(error) = self.flush(cx) {
            promise.reject_error(cx, error);
            return promise;
        }
        if self.errored.get() {
            promise.reject_error(cx, Error::HierarchyRequest(None));
        } else {
            promise.resolve_native(cx, &());
        }
        promise
    }

    /// abort step: drop the buffered markup without inserting.
    pub(crate) fn abort(&self, cx: &mut JSContext, global: &GlobalScope) -> RootedPromise {
        self.closed.set(true);
        *self.buffer.borrow_mut() = DOMString::new();
        Promise::new_resolved(cx, global, ())
    }
}

/// A [`SanitizerMember`] carrying a pre-resolved sanitizer instance.
struct ResolvedSanitizerOptions {
    sanitizer: SanitizerOrSanitizerConfigOrSanitizerPresets,
}

impl SanitizerMember for ResolvedSanitizerOptions {
    fn sanitizer(&self) -> &SanitizerOrSanitizerConfigOrSanitizerPresets {
        &self.sanitizer
    }
}

/// Create a WritableStream whose underlying sink streams HTML into the given
/// insertion position.
pub(crate) fn create_html_streaming_writable(
    cx: &mut JSContext,
    global: &GlobalScope,
    context_element: &Element,
    parent: &Node,
    reference_child: Option<&Node>,
    run_scripts: bool,
    safe: bool,
    options: &impl SanitizerMember,
) -> Fallible<DomRoot<WritableStream>> {
    // Resolve the sanitizer eagerly; the configuration is a value object, so
    // resolving at creation rather than at close is unobservable.
    let window = parent.owner_window();
    let sanitizer = Sanitizer::get_sanitizer_instance_from_options(cx, &window, options, safe)?;
    let sink = StreamHTMLSink::new(
        context_element,
        parent,
        reference_child,
        run_scripts,
        safe,
        &sanitizer,
    );
    let size_algorithm = extract_size_algorithm(cx, &Default::default());
    create_writable_stream(
        cx,
        global,
        1.0,
        size_algorithm,
        UnderlyingSinkTypeRef::StreamHTML(sink),
    )
}

/// Validate the streaming target shared by all element/shadow-root methods
/// and create the writable stream.
/// <https://html.spec.whatwg.org/multipage/#html-streaming-methods>
pub(crate) fn stream_html_for_element(
    cx: &mut JSContext,
    element: &Element,
    target: &Node,
    kind: StreamInsertionKind,
    run_scripts: bool,
    safe: bool,
    options: &impl SanitizerMember,
) -> Fallible<DomRoot<WritableStream>> {
    // Throws a "NotSupportedError" if element is an HTML or SVG script element.
    if element.local_name() == &local_name!("script") &&
        (*element.namespace() == ns!(html) || *element.namespace() == ns!(svg))
    {
        return Err(Error::NotSupported(None));
    }
    let is_html_element =
        element.local_name() == &local_name!("html") && *element.namespace() == ns!(html);
    if is_html_element &&
        matches!(
            kind,
            StreamInsertionKind::Append | StreamInsertionKind::Prepend
        )
    {
        return Err(Error::HierarchyRequest(None));
    }
    let reference_child = match kind {
        StreamInsertionKind::ReplaceChildren => {
            // Removes element's children (or the template contents's children).
            Node::replace_all(cx, None, target);
            None
        },
        StreamInsertionKind::Append => None,
        // While streaming, content is inserted before the node that was the
        // target's first child when the method was called.
        StreamInsertionKind::Prepend => target.GetFirstChild(),
        StreamInsertionKind::Before |
        StreamInsertionKind::After |
        StreamInsertionKind::ReplaceNode => unreachable!(),
    };
    create_html_streaming_writable(
        cx,
        &element.owner_global(),
        element,
        target,
        reference_child.as_deref(),
        run_scripts,
        safe,
        options,
    )
}

/// Validate the streaming target for the child-node methods (before/after/
/// replaceWith) and create the writable stream.
/// <https://html.spec.whatwg.org/multipage/#html-streaming-methods>
pub(crate) fn stream_html_for_child_node(
    cx: &mut JSContext,
    node: &Node,
    kind: StreamInsertionKind,
    run_scripts: bool,
    safe: bool,
    options: &impl SanitizerMember,
) -> Fallible<DomRoot<WritableStream>> {
    // Throws a "HierarchyRequestError" if node's parent is null, a Document,
    // an html element, a template element, or a DocumentFragment without a host.
    let Some(parent) = node.GetParentNode() else {
        return Err(Error::HierarchyRequest(None));
    };
    if parent.is::<crate::dom::document::Document>() {
        return Err(Error::HierarchyRequest(None));
    }
    if let Some(element) = parent.downcast::<Element>() {
        let is_html =
            element.local_name() == &local_name!("html") && *element.namespace() == ns!(html);
        let is_template = element.local_name() == &local_name!("template");
        if is_html || is_template {
            return Err(Error::HierarchyRequest(None));
        }
    }
    let fragment_host = parent
        .downcast::<DocumentFragment>()
        .and_then(|fragment| fragment.host());
    if parent.is::<DocumentFragment>() && fragment_host.is_none() {
        return Err(Error::HierarchyRequest(None));
    }
    // Throws a "NotSupportedError" if node's parent is an HTML or SVG script element.
    if let Some(element) = parent.downcast::<Element>() {
        if element.local_name() == &local_name!("script") &&
            (*element.namespace() == ns!(html) || *element.namespace() == ns!(svg))
        {
            return Err(Error::NotSupported(None));
        }
    }
    // node's parent (or, if that parent is a shadow root or template contents,
    // its host) provides context for the HTML parser.
    let context_element = parent
        .downcast::<Element>()
        .map(DomRoot::from_ref)
        .or(fragment_host);
    let Some(context_element) = context_element else {
        return Err(Error::HierarchyRequest(None));
    };
    let context = Element::fragment_parsing_context(
        cx,
        &parent.owner_doc(),
        Some(&context_element),
    );
    let reference_child = match kind {
        // streamBeforeHTML: content is inserted before node.
        StreamInsertionKind::Before => Some(DomRoot::from_ref(node)),
        // streamAfterHTML / streamReplaceWithHTML: content is inserted before
        // the node that was node's next sibling when the method was called.
        StreamInsertionKind::After | StreamInsertionKind::ReplaceNode => node.GetNextSibling(),
        StreamInsertionKind::ReplaceChildren |
        StreamInsertionKind::Append |
        StreamInsertionKind::Prepend => unreachable!(),
    };
    if matches!(kind, StreamInsertionKind::ReplaceNode) {
        // Removes node.
        node.remove_self(cx);
    }
    create_html_streaming_writable(
        cx,
        &parent.owner_global(),
        &context,
        &parent,
        reference_child.as_deref(),
        run_scripts,
        safe,
        options,
    )
}
