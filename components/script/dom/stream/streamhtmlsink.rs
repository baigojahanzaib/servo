/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use html5ever::buffer_queue::BufferQueue;
use html5ever::tendril::StrTendril;
use html5ever::{local_name, ns};
use js::context::JSContext;
use js::rust::HandleValue as SafeHandleValue;
use script_bindings::cell::DomRefCell;

use crate::dom::bindings::codegen::UnionTypes::SanitizerOrSanitizerConfigOrSanitizerPresets;
use js::conversions::{ConversionResult, FromJSValConvertible};
use script_bindings::conversions::StringificationBehavior;
use script_bindings::inheritance::Castable;
use crate::dom::bindings::codegen::GenericBindings::DocumentBinding::DocumentMethods;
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
use script_traits::DocumentActivity;
use crate::dom::document::{Document, HasBrowsingContext, IsHTMLDocument};
use crate::event_loop::document_loader::DocumentLoader;
use crate::dom::servoparser::{FragmentContext, ParsingAlgorithm};
use crate::dom::servoparser::html::Tokenizer as HtmlTokenizer;
use crate::dom::html::scripting::htmlscriptelement::HTMLScriptElement;
use crate::dom::iterators::ShadowIncluding;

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
    /// The persistent fragment parser state, created lazily on first write
    /// (safe streams only).
    parser: DomRefCell<Option<StreamingParserState>>,
    /// Raw markup buffer for unsafe streams, whose script-execution timing
    /// requires close-time insertion semantics.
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
    /// Scripts inserted so far, in tree order, awaiting close-time execution
    /// when runScripts is enabled.
    pending_scripts: DomRefCell<Vec<Dom<HTMLScriptElement>>>,
}

/// Persistent state of the incremental fragment parser: an html5ever
/// tokenizer feeding a tree builder whose output accumulates under the html
/// root of an inert document.
#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct StreamingParserState {
    document: Dom<Document>,
    tokenizer: HtmlTokenizer,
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
            parser: DomRefCell::new(None),
            buffer: DomRefCell::new(DOMString::new()),
            context_element: Dom::from_ref(context_element),
            parent: Dom::from_ref(parent),
            reference_child: reference_child.map(Dom::from_ref),
            run_scripts,
            safe,
            sanitizer: Dom::from_ref(sanitizer),
            closed: Cell::new(false),
            errored: Cell::new(false),
            pending_scripts: DomRefCell::new(Vec::new()),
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

    /// Lazily create the persistent fragment parser: an inert document and an
    /// incremental html5ever tokenizer in fragment mode, bound to the context
    /// element for tokenizer-state decisions.
    fn ensure_parser(&self, cx: &mut JSContext) {
        if self.parser.borrow().is_some() {
            return;
        }
        let context_node = self.context_element.upcast::<Node>();
        let context_document = context_node.owner_doc();
        let window = context_document.window();
        let url = context_document.url();
        let loader = DocumentLoader::new_with_threads(
            context_document.loader().resource_threads().clone(),
            Some(url.clone()),
        );
        let document = Document::new(
            cx,
            &window,
            HasBrowsingContext::No,
            Some(url.clone()),
            context_document.about_base_url(),
            context_document.origin().clone(),
            IsHTMLDocument::HTMLDocument,
            None,
            None,
            DocumentActivity::Inactive,
            loader,
            None,
            None,
            false,
            true,
            Some(context_document.insecure_requests_policy()),
            context_document.has_trustworthy_ancestor_or_current_origin(),
            context_document.custom_element_reaction_stack(),
            context_document.creation_sandboxing_flag_set(),
            context_document.pipeline_id(),
            context_document.image_cache(),
        );
        document.set_quirks_mode(context_document.quirks_mode());
        document.set_inert_scaffolding();
        let form = context_node
            .inclusive_ancestors(ShadowIncluding::No)
            .find(|element| element.is::<crate::dom::html::htmlformelement::HTMLFormElement>());
        let fragment_context = FragmentContext {
            context_elem: context_node,
            form_elem: form.as_deref(),
            context_element_allows_scripting: context_document.scripting_enabled(),
        };
        let tokenizer = HtmlTokenizer::new(
            &document,
            url,
            Some(fragment_context),
            ParsingAlgorithm::Fragment,
        );
        *self.parser.borrow_mut() = Some(StreamingParserState {
            document: Dom::from_ref(&document),
            tokenizer,
        });
    }

    /// Move all parsed content accumulated under the inert document's root
    /// into the live insertion point. Nodes moved out of the parse tree keep
    /// receiving parser output when still open — the tree builder operates on
    /// node handles directly — so moving them early is what makes insertion
    /// progressive: content is visible after each write, and open trailing
    /// nodes grow in place in the live tree.
    fn sync_insertions(&self, cx: &mut JSContext) -> Fallible<()> {
        let Some(root) = ({
            let parser = self.parser.borrow();
            parser
                .as_ref()
                .and_then(|state| state.document.GetDocumentElement())
        }) else {
            return Ok(());
        };
        let root_node = root.upcast::<Node>();
        loop {
            let Some(child) = root_node.GetFirstChild() else {
                break;
            };
            // Sanitize the subtree in a fragment wrapper, mirroring the
            // close-time filtering semantics per batch. The fragment MUST be
            // owned by the inert parse document: using the live context
            // document here would adopt the unsanitized subtree into an
            // active document before filtering, making its inline handlers
            // script-live — the security hole this scaffolding exists to close.
            let inert_document = root_node.owner_doc();
            let fragment = DomRoot::upcast::<Node>(DocumentFragment::new(cx, &inert_document));
            fragment
                .AppendChild(cx, &child)
                .expect("Must be able to append child to fragment");
            self.sanitizer.sanitize(cx, &fragment, self.safe)?;

            let reference = if self.reference_valid() {
                self.reference_child.as_deref()
            } else {
                None
            };
            let inserted: Vec<DomRoot<Node>> = fragment.children().collect();
            for node in &inserted {
                // Top-level streamed text merges into the trailing text node
                // at the insertion point — including one that was already in
                // the target before streaming started — via character data
                // mutation rather than inserting a sibling, per the spec's
                // text coalescing rules.
                if node.is::<crate::dom::text::Text>() {
                    let preceding = match reference {
                        Some(reference) => reference.GetPreviousSibling(),
                        None => self.parent.GetLastChild(),
                    };
                    let merge_target = preceding.filter(|p| p.is::<crate::dom::text::Text>());
                    if let Some(preceding_text) = merge_target {
                        let data = node
                            .downcast::<crate::dom::characterdata::CharacterData>()
                            .expect("text is character data")
                            .data()
                            .clone();
                        preceding_text
                            .downcast::<crate::dom::characterdata::CharacterData>()
                            .expect("text is character data")
                            .append_data(cx, &data);
                        continue;
                    }
                }
                self.parent.InsertBefore(cx, node, reference)?;
            }
            if self.run_scripts {
                for node in &inserted {
                    for descendant in node.traverse_preorder(ShadowIncluding::No) {
                        if let Some(script) = descendant.downcast::<HTMLScriptElement>() {
                            self.pending_scripts
                                .borrow_mut()
                                .push(Dom::from_ref(script));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Insert the buffered markup for an unsafe stream exactly as the
    /// positional insertion methods would, at most once per terminal event
    /// sequence; used at close and when a write-time error terminates input.
    fn insert_buffered_unsafe(&self, cx: &mut JSContext, execute_scripts: bool) -> Fallible<()> {
        if self.buffer.borrow().str().is_empty() {
            return Ok(());
        }
        let reference = if self.reference_valid() {
            self.reference_child.as_deref()
        } else {
            None
        };
        let markup = self.buffer.borrow().clone();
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
            self.run_scripts && execute_scripts,
        )?;
        *self.buffer.borrow_mut() = DOMString::new();
        Ok(())
    }

    /// write step: convert the chunk, feed it to the persistent tokenizer and
    /// progressively insert the newly parsed content.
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
            if !self.safe {
                // Content written before the displacement is inserted
                // immediately, as it would already have been in a fully
                // progressive implementation.
                let _ = self.insert_buffered_unsafe(cx, false);
            }
            let promise = Promise::new(cx, global);
            promise.reject_error(cx, Error::HierarchyRequest(None));
            return promise;
        }
        if !self.safe {
            // Unsafe streams keep close-time insertion semantics: progressive
            // visibility of script-bearing content interacts with script
            // preparation timing in ways that need the full streaming script
            // machinery (follow-up work). The buffered path reproduces the
            // positional-insertion behavior exactly.
            let mut buffer = self.buffer.borrow_mut();
            let mut accumulated = buffer.str().to_owned();
            accumulated.push_str(&converted.str());
            *buffer = DOMString::from(accumulated);
            return Promise::new_resolved(cx, global, ());
        }
        self.ensure_parser(cx);
        {
            let parser = self.parser.borrow();
            let state = parser.as_ref().expect("parser just created");
            let text = converted.str().to_owned();
            if !text.is_empty() {
                let mut queue = BufferQueue::default();
                queue.push_back(StrTendril::from(text));
                // The tokenizer suspends when it hits a script end tag,
                // yielding the script for execution — in inert scaffolding
                // the script never executes, but the tokenizer MUST be resumed
                // or the rest of the input never parses (trailing content was
                // silently dropped behind any stripped script).
                loop {
                    use markup5ever::TokenizerResult;
                    match state.tokenizer.feed(&queue) {
                        TokenizerResult::Done => break,
                        // Scripting is suppressed for the inert document —
                        // resume feeding without executing, mirroring the
                        // document parser's loop minus preparation.
                        TokenizerResult::Script(_) => continue,
                        TokenizerResult::EncodingIndicator(_) => continue,
                    }
                }
            }
        }
        let promise = Promise::new(cx, global);
        match self.sync_insertions(cx) {
            Ok(()) => promise.resolve_native(cx, &()),
            Err(error) => {
                self.errored.set(true);
                promise.reject_error(cx, error);
            },
        }
        promise
    }

    /// close step: end the tokenizer and insert the remaining parsed content.
    pub(crate) fn close(&self, cx: &mut JSContext, global: &GlobalScope) -> RootedPromise {
        let promise = Promise::new(cx, global);
        if self.closed.get() {
            promise.resolve_native(cx, &());
            return promise;
        }
        self.closed.set(true);

        if !self.safe {
            // Scripts do not execute when the stream errored or the insertion
            // reference was detached before close, even though the content
            // itself is still inserted at the fallback position.
            let execute_scripts = !self.errored.get() && self.reference_valid();
            if let Err(error) = self.insert_buffered_unsafe(cx, execute_scripts) {
                promise.reject_error(cx, error);
                return promise;
            }
            if self.errored.get() {
                promise.reject_error(cx, Error::HierarchyRequest(None));
            } else {
                promise.resolve_native(cx, &());
            }
            return promise;
        }
        // Content accepted before any error is always inserted: the parser
        // tree only contains writes that completed validation, so a final sync
        // reproduces the pre-displacement end state exactly.
        if self.parser.borrow().is_some() {
            {
                let parser = self.parser.borrow();
                if let Some(state) = parser.as_ref() {
                    state.tokenizer.end();
                }
            }
            if let Err(error) = self.sync_insertions(cx) {
                promise.reject_error(cx, error);
                return promise;
            }
        }
        if !self.errored.get() {
            if self.run_scripts {
                let scripts: Vec<DomRoot<HTMLScriptElement>> = self
                    .pending_scripts
                    .borrow()
                    .iter()
                    .map(|script| DomRoot::from_ref(&**script))
                    .collect();
                for script in scripts {
                    script.set_already_started(false);
                    script.set_parser_inserted(false);
                    script.prepare(cx, None);
                }
            }
            promise.resolve_native(cx, &());
        } else {
            promise.reject_error(cx, Error::HierarchyRequest(None));
        }
        promise
    }

    /// abort step: stop parsing; content already inserted stays.
    pub(crate) fn abort(&self, cx: &mut JSContext, global: &GlobalScope) -> RootedPromise {
        self.closed.set(true);
        self.errored.set(true);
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
