/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Lazy JS wrapper materialization for parser-created DOM nodes (`sec-spec-lazy-wrappers`).
//!
//! Parser-created `Text`, `Comment`, and eligible plain HTML `Element` nodes are allocated
//! directly as Rust `Box<N>` entries owned by their `Document`'s [`UnwrappedNodeTable`] with
//! `Reflector::object == null` and `proto_id` pre-set. No SpiderMonkey `JSObject` is allocated
//! until JS first touches the node (via `ToJSValConvertible` or an explicit `ensure_wrapped`),
//! at which point ownership transfers one-way to SpiderMonkey's GC finalizer.

use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use html5ever::{QualName, local_name, ns};
use js::context::JSContext;
use js::gc::Traceable as JSTraceable;
use js::jsapi::{JSObject, JSTracer};
use malloc_size_of::{MallocSizeOf, MallocSizeOfOps};
use rustc_hash::FxHashMap;
use script_bindings::conversions::IDLInterface;
use script_bindings::inheritance::Castable;
use script_bindings::refcounted::is_trusted_referenced;
use script_bindings::reflector::{
    DomObject, DomObjectWrap, HasPrototype, LazyWrapperHooks, PrototypeInitializer,
    WeakReferenceableDomObjectWrap, set_lazy_wrapper_hooks,
};
use script_bindings::root::{DomRoot, is_stack_rooted};

use crate::DomTypeHolder;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::globalscope::GlobalScope;
use crate::dom::node::{Node, NodeFlags};

static STATS_ENABLED: OnceLock<bool> = OnceLock::new();
static LAZY_WRAPPERS_ENABLED: OnceLock<bool> = OnceLock::new();
static LAZY_CREATED: AtomicU64 = AtomicU64::new(0);
static LAZY_MATERIALIZED: AtomicU64 = AtomicU64::new(0);
static LAZY_DETACHED_FREED: AtomicU64 = AtomicU64::new(0);
static LAZY_DOC_DROPPED: AtomicU64 = AtomicU64::new(0);
static EAGER_NODES_CREATED: AtomicU64 = AtomicU64::new(0);

#[inline]
pub(crate) fn wrapper_stats_enabled() -> bool {
    *STATS_ENABLED.get_or_init(|| {
        std::env::var("FEATHER_WRAPPER_STATS")
            .ok()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    })
}

#[inline]
pub(crate) fn record_eager_node_created() {
    if wrapper_stats_enabled() {
        EAGER_NODES_CREATED.fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) fn maybe_log_wrapper_stats(reason: &str) {
    if !wrapper_stats_enabled() {
        return;
    }
    let created = LAZY_CREATED.load(Ordering::Relaxed);
    let materialized = LAZY_MATERIALIZED.load(Ordering::Relaxed);
    let detached_freed = LAZY_DETACHED_FREED.load(Ordering::Relaxed);
    let doc_dropped = LAZY_DOC_DROPPED.load(Ordering::Relaxed);
    let eager = EAGER_NODES_CREATED.load(Ordering::Relaxed);
    let live_unwrapped = created
        .saturating_sub(materialized)
        .saturating_sub(detached_freed)
        .saturating_sub(doc_dropped);
    let unwrapped_pct = if created > 0 {
        (created.saturating_sub(materialized) as f64 / created as f64) * 100.0
    } else {
        0.0
    };
    eprintln!(
        "[FEATHER_WRAPPER_STATS] ({reason}) lazy_created={created} lazy_materialized={materialized} \
         never_wrapped_pct={unwrapped_pct:.1}% live_unwrapped={live_unwrapped} \
         detached_freed={detached_freed} doc_dropped={doc_dropped} eager_nodes={eager}"
    );
}

thread_local! {
    /// Active nesting depth of parser lazy-wrapper scopes on this script thread.
    static LAZY_WRAP_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// RAII guard enabling lazy wrapper allocation inside `Node::reflect_node_with_proto`.
pub(crate) struct LazyWrapScope {
    active: bool,
}

impl LazyWrapScope {
    #[inline]
    pub(crate) fn enter(enabled: bool) -> Self {
        if enabled {
            LAZY_WRAP_DEPTH.with(|d| d.set(d.get() + 1));
        }
        Self { active: enabled }
    }
}

impl Drop for LazyWrapScope {
    #[inline]
    fn drop(&mut self) {
        if self.active {
            LAZY_WRAP_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        }
    }
}

#[inline]
pub(crate) fn lazy_wrappers_enabled() -> bool {
    *LAZY_WRAPPERS_ENABLED.get_or_init(|| {
        std::env::var("FEATHER_LAZY_WRAPPERS")
            .ok()
            .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
    })
}

#[inline]
pub(crate) fn is_lazy_wrap_active() -> bool {
    lazy_wrappers_enabled() && LAZY_WRAP_DEPTH.with(|d| d.get() > 0)
}

/// Type-erased operations for a concrete unwrapped DOM node type `N`.
pub(crate) struct LazyNodeVTable {
    pub(crate) drop_fn: unsafe fn(*mut c_void),
    pub(crate) trace_fn: unsafe fn(*const c_void, *mut JSTracer),
    pub(crate) wrap_fn: unsafe fn(&mut JSContext, &GlobalScope, *const c_void) -> *mut JSObject,
}

impl LazyNodeVTable {
    #[expect(unsafe_code)]
    pub(crate) fn for_type<N>() -> &'static Self
    where
        N: DomObject
            + DomObjectWrap<DomTypeHolder>
            + crate::dom::bindings::conversions::DerivedFrom<Node>,
    {
        unsafe fn drop_impl<N>(ptr: *mut c_void) {
            unsafe {
                drop(Box::from_raw(ptr as *mut N));
            }
        }

        unsafe fn trace_impl<N: DomObject>(ptr: *const c_void, tracer: *mut JSTracer) {
            unsafe {
                (*(ptr as *const N)).trace(tracer);
            }
        }

        unsafe fn wrap_impl<
            N: DomObject
                + DomObjectWrap<DomTypeHolder>
                + crate::dom::bindings::conversions::DerivedFrom<Node>,
        >(
            cx: &mut JSContext,
            scope: &GlobalScope,
            ptr: *const c_void,
        ) -> *mut JSObject {
            let obj = unsafe { N::WRAP_EXISTING(cx, scope, ptr as *const N) };
            Node::report_external_memory(unsafe { &*(ptr as *const N) });
            obj
        }

        // Const promotion produces a single static vtable per concrete node type `N`.
        const {
            &LazyNodeVTable {
                drop_fn: drop_impl::<N>,
                trace_fn: trace_impl::<N>,
                wrap_fn: wrap_impl::<N>,
            }
        }
    }

    #[expect(unsafe_code)]
    pub(crate) fn for_rc_type<N>() -> &'static Self
    where
        N: DomObject
            + WeakReferenceableDomObjectWrap<DomTypeHolder>
            + crate::dom::bindings::conversions::DerivedFrom<Node>,
    {
        unsafe fn drop_rc_impl<N>(ptr: *mut c_void) {
            unsafe {
                drop(Rc::from_raw(ptr as *const N));
            }
        }

        unsafe fn trace_impl<N: DomObject>(ptr: *const c_void, tracer: *mut JSTracer) {
            unsafe {
                (*(ptr as *const N)).trace(tracer);
            }
        }

        unsafe fn wrap_rc_impl<
            N: DomObject
                + WeakReferenceableDomObjectWrap<DomTypeHolder>
                + crate::dom::bindings::conversions::DerivedFrom<Node>,
        >(
            cx: &mut JSContext,
            scope: &GlobalScope,
            ptr: *const c_void,
        ) -> *mut JSObject {
            let obj = unsafe { N::WRAP_EXISTING(cx, scope, ptr as *const N) };
            Node::report_external_memory(unsafe { &*(ptr as *const N) });
            obj
        }

        const {
            &LazyNodeVTable {
                drop_fn: drop_rc_impl::<N>,
                trace_fn: trace_impl::<N>,
                wrap_fn: wrap_rc_impl::<N>,
            }
        }
    }
}

/// Document-owned registry of unwrapped DOM nodes (`Reflector::object == null`).
///
/// Every entry owns its heap `Box<N>` until either:
/// 1. JS touches the node -> `materialize_lazy_node` allocates the `JSObject` and removes
///    the entry so SpiderMonkey's finalizer owns `Box<N>` thereafter;
/// 2. The node is detached with no JS references -> `sweep_detached` drops `Box<N>` immediately;
/// 3. The owning `Document` is adopted away -> `Node::set_owner_doc` moves the entry; or
/// 4. The owning `Document` is finalized -> `Drop for UnwrappedNodeTable` drops remaining entries.
pub(crate) struct UnwrappedNodeTable {
    entries: FxHashMap<*const c_void, &'static LazyNodeVTable>,
    detached_candidates: Vec<*const c_void>,
}

impl Default for UnwrappedNodeTable {
    fn default() -> Self {
        Self {
            entries: FxHashMap::default(),
            detached_candidates: Vec::new(),
        }
    }
}

impl MallocSizeOf for UnwrappedNodeTable {
    fn size_of(&self, _ops: &mut MallocSizeOfOps) -> usize {
        self.entries.capacity()
            * (size_of::<*const c_void>() + size_of::<&'static LazyNodeVTable>())
            + self.detached_candidates.capacity() * size_of::<*const c_void>()
    }
}

#[expect(unsafe_code)]
unsafe impl JSTraceable for UnwrappedNodeTable {
    unsafe fn trace(&self, tracer: *mut JSTracer) {
        // Trace every unwrapped node's Rust fields ONCE per GC cycle.
        // Because `Dom<T>::trace` skips null reflectors, this visits each unwrapped
        // node in O(N) with zero recursion and keeps all wrapped descendants,
        // event listeners, and rare data alive.
        for (&ptr, &vtable) in &self.entries {
            unsafe {
                (vtable.trace_fn)(ptr, tracer);
            }
        }
    }
}

impl Drop for UnwrappedNodeTable {
    #[expect(unsafe_code)]
    fn drop(&mut self) {
        let count = self.entries.len() as u64;
        if count == 0 {
            return;
        }
        // Clear tree links first so dropping one node never observes a freed sibling/parent.
        for &ptr in self.entries.keys() {
            unsafe {
                (*(ptr as *const Node)).clear_links_for_unwrapped_drop();
            }
        }
        for (ptr, vtable) in self.entries.drain() {
            unsafe {
                (vtable.drop_fn)(ptr as *mut c_void);
            }
        }
        self.detached_candidates.clear();
        if wrapper_stats_enabled() {
            LAZY_DOC_DROPPED.fetch_add(count, Ordering::Relaxed);
            maybe_log_wrapper_stats("doc_drop");
        }
    }
}

impl UnwrappedNodeTable {
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn insert(&mut self, ptr: *const c_void, vtable: &'static LazyNodeVTable) {
        let prev = self.entries.insert(ptr, vtable);
        debug_assert!(prev.is_none(), "Duplicate unwrapped node registration");
    }

    pub(crate) fn get(&self, ptr: *const c_void) -> Option<&'static LazyNodeVTable> {
        self.entries.get(&ptr).copied()
    }

    pub(crate) fn remove(&mut self, ptr: *const c_void) -> Option<&'static LazyNodeVTable> {
        self.entries.remove(&ptr)
    }

    pub(crate) fn note_detached(&mut self, ptr: *const c_void) {
        if self.entries.contains_key(&ptr) {
            self.detached_candidates.push(ptr);
        }
    }

    /// Deterministically free detached unwrapped subtrees that have no wrapped
    /// descendants, no stack roots, no `Trusted<T>` references, no shadow roots,
    /// no `MutationRecord`/`NodeList` references, and no external document-level pins.
    ///
    /// Returns `(freed_count, nodes_to_materialize)` where `nodes_to_materialize`
    /// contains unwrapped nodes belonging to detached subtrees that also hold a
    /// wrapped descendant or shadow root (so SpiderMonkey GC can reclaim them once
    /// JS drops the wrapped reference).
    #[expect(unsafe_code)]
    pub(crate) fn sweep_detached(
        &mut self,
        is_pinned: impl Fn(*const c_void) -> bool,
        mut on_before_free: impl FnMut(&Node),
    ) -> (usize, Vec<DomRoot<Node>>) {
        if self.detached_candidates.is_empty() {
            return (0, Vec::new());
        }
        let candidates = std::mem::take(&mut self.detached_candidates);
        let mut to_free: Vec<*const c_void> = Vec::new();
        let mut to_materialize: Vec<DomRoot<Node>> = Vec::new();
        let mut stack: Vec<*const Node> = Vec::new();
        let mut subtree: Vec<*const c_void> = Vec::new();

        for root_ptr in candidates {
            if !self.entries.contains_key(&root_ptr) {
                continue;
            }
            let root_node = unsafe { &*(root_ptr as *const Node) };
            // Skip if re-attached to a parent or materialized since removal.
            if root_node.reflector().is_wrapped() || root_node.has_parent_node_raw() {
                continue;
            }

            stack.clear();
            subtree.clear();
            stack.push(root_node as *const Node);
            let mut safe = true;
            let mut has_wrapped_link = false;

            while let Some(node_ptr) = stack.pop() {
                let raw = node_ptr as *const c_void;
                let node = unsafe { &*node_ptr };

                let is_wrapped_or_external =
                    node.reflector().is_wrapped() || !self.entries.contains_key(&raw);
                let shadow_root = node.downcast::<Element>().and_then(|e| e.shadow_root());
                let has_shadow = shadow_root.is_some();

                if is_wrapped_or_external || has_shadow {
                    safe = false;
                    has_wrapped_link = true;
                    if !is_wrapped_or_external {
                        subtree.push(raw);
                    }
                } else {
                    if node.get_flag(NodeFlags::NO_EAGER_DETACH_FREE)
                        || is_stack_rooted(raw)
                        || is_trusted_referenced(raw)
                        || is_pinned(raw)
                    {
                        safe = false;
                    }
                    subtree.push(raw);
                }

                if let Some(sr) = shadow_root {
                    let sr_node = sr.upcast::<Node>();
                    let mut sc = sr_node.first_child_raw();
                    while let Some(c) = sc {
                        stack.push(c);
                        sc = unsafe { (*c).next_sibling_raw() };
                    }
                }

                let mut child = node.first_child_raw();
                while let Some(c) = child {
                    stack.push(c);
                    child = unsafe { (*c).next_sibling_raw() };
                }
            }

            if safe {
                for &ptr in &subtree {
                    unsafe {
                        let node = &*(ptr as *const Node);
                        on_before_free(node);
                        node.clear_links_for_unwrapped_drop();
                    }
                }
                to_free.extend_from_slice(&subtree);
            } else if has_wrapped_link {
                for &ptr in &subtree {
                    if self.entries.contains_key(&ptr) {
                        to_materialize.push(DomRoot::from_ref(unsafe { &*(ptr as *const Node) }));
                    }
                }
            }
        }

        let mut freed = 0usize;
        for ptr in to_free {
            if let Some(vtable) = self.entries.remove(&ptr) {
                unsafe {
                    (vtable.drop_fn)(ptr as *mut c_void);
                }
                freed += 1;
            }
        }

        if freed > 0 && wrapper_stats_enabled() {
            LAZY_DETACHED_FREED.fetch_add(freed as u64, Ordering::Relaxed);
        }
        (freed, to_materialize)
    }
}

/// Register a newly heap-allocated `Box<N>` as a lazily-wrapped node owned by `document`.
#[expect(unsafe_code)]
pub(crate) fn register_lazy_node<N>(mut node: Box<N>, document: &Document) -> DomRoot<N>
where
    N: DomObject
        + DomObjectWrap<DomTypeHolder>
        + PrototypeInitializer
        + HasPrototype
        + crate::dom::bindings::conversions::DerivedFrom<Node>,
{
    node.set_proto_id(N::PROTOTYPE_ID);
    let raw_ptr = Box::into_raw(node);
    let vtable = LazyNodeVTable::for_type::<N>();
    document.insert_unwrapped_node(raw_ptr as *const c_void, vtable);
    if wrapper_stats_enabled() {
        LAZY_CREATED.fetch_add(1, Ordering::Relaxed);
    }
    DomRoot::from_ref(unsafe { &*raw_ptr })
}

/// Register a newly heap-allocated `Rc<N>` (weak-referenceable DOM node such as plain HTML
/// elements) as a lazily-wrapped node owned by `document`.
#[expect(unsafe_code)]
pub(crate) fn register_lazy_rc_node<N>(mut node: Rc<N>, document: &Document) -> DomRoot<N>
where
    N: DomObject
        + WeakReferenceableDomObjectWrap<DomTypeHolder>
        + PrototypeInitializer
        + HasPrototype
        + crate::dom::bindings::conversions::DerivedFrom<Node>,
{
    Rc::get_mut(&mut node)
        .expect("freshly allocated Rc node must have strong count 1")
        .set_proto_id(N::PROTOTYPE_ID);
    let raw_ptr = Rc::into_raw(node);
    let vtable = LazyNodeVTable::for_rc_type::<N>();
    document.insert_unwrapped_node(raw_ptr as *const c_void, vtable);
    if wrapper_stats_enabled() {
        LAZY_CREATED.fetch_add(1, Ordering::Relaxed);
    }
    DomRoot::from_ref(unsafe { &*raw_ptr })
}

/// Ensure an unwrapped DOM node has its SpiderMonkey `JSObject` reflector materialized.
/// Idempotent and one-way.
#[expect(unsafe_code)]
pub(crate) fn ensure_node_wrapped(cx: &mut JSContext, node: &Node) -> *mut JSObject {
    let existing = node.reflector().get_jsobject().get();
    if !existing.is_null() {
        return existing;
    }
    unsafe { materialize_lazy_node(cx, node as *const Node as *const c_void) }
}

#[expect(unsafe_code)]
unsafe fn materialize_lazy_node(cx: &mut JSContext, ptr: *const c_void) -> *mut JSObject {
    let node = unsafe { &*(ptr as *const Node) };
    let existing = node.reflector().get_jsobject().get();
    if !existing.is_null() {
        return existing;
    }

    let doc = node.owner_doc();
    // Look up vtable WITHOUT removing yet: if `wrap_fn` triggers a GC while allocating
    // the JSObject, `Document::trace` must still trace `node`'s fields until `init_reflector`
    // installs the new JSObject.
    let vtable = doc
        .get_unwrapped_node_vtable(ptr)
        .expect("Unwrapped node missing from owner Document's UnwrappedNodeTable");
    let global = doc.window().upcast::<GlobalScope>();

    let obj = {
        let mut realm = crate::realms::enter_auto_realm(cx, global);
        unsafe { (vtable.wrap_fn)(&mut realm, global, ptr) }
    };
    assert!(!obj.is_null());

    // Now that SpiderMonkey owns `Box<N>` / `Rc<N>` via its finalizer, remove it from
    // Document's unwrapped table so it will never be double-freed.
    // (External memory accounting was already applied with concrete type `N` inside `wrap_fn`.)
    let removed = doc.take_unwrapped_node(ptr);
    debug_assert!(removed.is_some());

    if wrapper_stats_enabled() {
        LAZY_MATERIALIZED.fetch_add(1, Ordering::Relaxed);
    }
    obj
}

#[expect(unsafe_code)]
unsafe fn trace_lazy_owner_doc(tracer: *mut JSTracer, ptr: *const c_void, proto_id: u16) {
    if proto_id >= Node::PROTO_FIRST && proto_id <= Node::PROTO_LAST {
        let node = unsafe { &*(ptr as *const Node) };
        unsafe { node.trace_owner_doc_only(tracer) };
    }
}

#[expect(unsafe_code)]
unsafe fn lazy_owner_global_jsobject(ptr: *const c_void, proto_id: u16) -> *mut JSObject {
    assert!(
        proto_id >= Node::PROTO_FIRST && proto_id <= Node::PROTO_LAST,
        "Unwrapped DOM object with non-Node proto_id={proto_id} in enter_auto_realm"
    );
    let node = unsafe { &*(ptr as *const Node) };
    node.owner_doc().window().reflector().get_jsobject().get()
}

/// Install the per-thread lazy-wrapper hooks into `script_bindings`.
pub(crate) fn install_lazy_wrapper_hooks() {
    set_lazy_wrapper_hooks(LazyWrapperHooks {
        materialize: materialize_lazy_node,
        trace_owner_doc: trace_lazy_owner_doc,
        owner_global_jsobject: lazy_owner_global_jsobject,
    });
}

/// Returns true if an HTML parser-created element with `name` (and no custom element
/// definition, no `is` attribute, and no inline `on*` event handler attributes) is
/// eligible for lazy JS wrapper allocation.
pub(crate) fn is_lazy_eligible_html_tag(name: &QualName) -> bool {
    if name.ns != ns!(html) {
        return false;
    }
    matches!(
        name.local,
        local_name!("a")
            | local_name!("abbr")
            | local_name!("acronym")
            | local_name!("address")
            | local_name!("article")
            | local_name!("aside")
            | local_name!("b")
            | local_name!("bdi")
            | local_name!("bdo")
            | local_name!("big")
            | local_name!("blockquote")
            | local_name!("body")
            | local_name!("br")
            | local_name!("caption")
            | local_name!("center")
            | local_name!("cite")
            | local_name!("code")
            | local_name!("col")
            | local_name!("colgroup")
            | local_name!("data")
            | local_name!("dd")
            | local_name!("del")
            | local_name!("dfn")
            | local_name!("dir")
            | local_name!("div")
            | local_name!("dl")
            | local_name!("dt")
            | local_name!("em")
            | local_name!("figcaption")
            | local_name!("figure")
            | local_name!("font")
            | local_name!("footer")
            | local_name!("h1")
            | local_name!("h2")
            | local_name!("h3")
            | local_name!("h4")
            | local_name!("h5")
            | local_name!("h6")
            | local_name!("head")
            | local_name!("header")
            | local_name!("hgroup")
            | local_name!("hr")
            | local_name!("html")
            | local_name!("i")
            | local_name!("ins")
            | local_name!("kbd")
            | local_name!("label")
            | local_name!("legend")
            | local_name!("li")
            | local_name!("main")
            | local_name!("mark")
            | local_name!("menu")
            | local_name!("nav")
            | local_name!("nobr")
            | local_name!("noframes")
            | local_name!("noscript")
            | local_name!("ol")
            | local_name!("p")
            | local_name!("pre")
            | local_name!("q")
            | local_name!("rp")
            | local_name!("rt")
            | local_name!("ruby")
            | local_name!("s")
            | local_name!("samp")
            | local_name!("section")
            | local_name!("small")
            | local_name!("span")
            | local_name!("strike")
            | local_name!("strong")
            | local_name!("sub")
            | local_name!("summary")
            | local_name!("sup")
            | local_name!("table")
            | local_name!("tbody")
            | local_name!("td")
            | local_name!("tfoot")
            | local_name!("th")
            | local_name!("thead")
            | local_name!("time")
            | local_name!("title")
            | local_name!("tr")
            | local_name!("tt")
            | local_name!("u")
            | local_name!("ul")
            | local_name!("var")
            | local_name!("wbr")
    )
}
