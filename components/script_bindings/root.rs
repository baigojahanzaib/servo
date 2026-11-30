/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::UnsafeCell;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;
use std::{fmt, mem, ptr};

use js::context::NoGC;
use js::gc::{Handle, Traceable as JSTraceable};
use js::jsapi::{Heap, JSObject, JSTracer};
use js::rust::GCMethods;
use malloc_size_of::{MallocSizeOf, MallocSizeOfOps};

use crate::assert::assert_in_script;
use crate::conversions::DerivedFrom;
use crate::dom::UnrootedDom;
use crate::inheritance::Castable;
use crate::reflector::{DomObject, HasPrototype, MutDomObject, PrototypeInitializer};
use crate::trace::trace_reflector;

/// A rooted value.
#[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_interior)]
pub struct Root<T: StableTraceObject> {
    /// The value to root.
    value: T,
    /// List that ensures correct dynamic root ordering
    root_list: *const RootCollection,
}

impl<T> Root<T>
where
    T: StableTraceObject + 'static,
{
    /// Create a new stack-bounded root for the provided value.
    /// It gives out references which cannot outlive this new `Root`.
    ///
    /// # Safety
    /// It must not outlive its associated `RootCollection`.
    pub unsafe fn new(value: T) -> Self {
        unsafe fn add_to_root_list(object: *const dyn JSTraceable) -> *const RootCollection {
            assert_in_script();
            STACK_ROOTS.with(|root_list| {
                unsafe { root_list.root(object) };
                root_list as *const _
            })
        }

        let root_list = unsafe { add_to_root_list(value.stable_trace_object()) };
        Root { value, root_list }
    }
}

/// `StableTraceObject` represents values that can be rooted through a stable address that will
/// not change for their whole lifetime.
/// It is an unsafe trait that requires implementors to ensure certain safety guarantees.
///
/// # Safety
///
/// Implementors of this trait must ensure that the `trace` method correctly accounts for all
/// owned and referenced objects, so that the garbage collector can accurately determine which
/// objects are still in use. Failing to adhere to this contract may result in undefined behavior,
/// such as use-after-free errors.
pub unsafe trait StableTraceObject {
    /// Returns a stable trace object which address won't change for the whole
    /// lifetime of the value.
    fn stable_trace_object(&self) -> *const dyn JSTraceable;
}

unsafe impl<T> StableTraceObject for Dom<T>
where
    T: DomObject,
{
    fn stable_trace_object(&self) -> *const dyn JSTraceable {
        self.reflector()
    }
}

unsafe impl<T> StableTraceObject for MaybeUnreflectedDom<T>
where
    T: DomObject,
{
    fn stable_trace_object(&self) -> *const dyn JSTraceable {
        // The trace hook for MaybeUnreflectedDom can be called before the
        // reflector has been initialized in the contained object. Since we still
        // want to treat the fields of the object as reachable, we explicitly trace
        // the object's fields in that case. Otherwise, we only need to trace the
        // reflector so the object's trace hook will be invoked automatically.
        #[repr(transparent)]
        struct MaybeUnreflectedStackRoot<T>(T);
        unsafe impl<T> JSTraceable for MaybeUnreflectedStackRoot<T>
        where
            T: DomObject,
        {
            unsafe fn trace(&self, tracer: *mut JSTracer) {
                if self.0.reflector().get_jsobject().is_null() {
                    unsafe { self.0.trace(tracer) };
                } else {
                    unsafe { self.0.reflector().trace(tracer) }
                }
            }
        }
        unsafe { &*(self.ptr.as_ptr() as *const T as *const MaybeUnreflectedStackRoot<T>) }
    }
}

impl<T> Deref for Root<T>
where
    T: Deref + StableTraceObject,
{
    type Target = <T as Deref>::Target;

    fn deref(&self) -> &Self::Target {
        assert_in_script();
        &self.value
    }
}

impl<T> Drop for Root<T>
where
    T: StableTraceObject,
{
    fn drop(&mut self) {
        unsafe {
            (*self.root_list).unroot(self.value.stable_trace_object());
        }
    }
}

impl<T: fmt::Debug + StableTraceObject> fmt::Debug for Root<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: fmt::Debug + DomObject> fmt::Debug for Dom<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        (**self).fmt(f)
    }
}

/// A traced reference to a DOM object
///
/// This type is critical to making garbage collection work with the DOM,
/// but it is very dangerous; if garbage collection happens with a `Dom<T>`
/// on the stack, the `Dom<T>` can point to freed memory.
///
/// This should only be used as a field in other DOM objects.
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
#[repr(transparent)]
pub struct Dom<T: DomObject> {
    ptr: ptr::NonNull<T>,
}

thread_local! {
    /// Whether SpiderMonkey incremental GC marking is potentially active on
    /// this thread. Set from the GC slice callback in script; while false
    /// (nearly all of execution) dropping a [`Dom`] costs one TLS branch.
    static IN_INCREMENTAL_MARKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether the thread is synchronously inside a GC slice callback
    /// window. Drops that happen here are finalization-driven teardown:
    /// the SATB barrier is never needed (owner and target are both
    /// garbage, so no live edge is being removed) and the target's Rust
    /// memory may already have been finalized and freed in the same
    /// sweep — dereferencing it would be use-after-free.
    static IN_GC_SLICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Called from the script runtime's GC slice callback at slice boundaries.
pub fn set_in_gc_slice(value: bool) {
    IN_GC_SLICE.with(|flag| flag.set(value));
}

/// Called from the script runtime's GC slice callback when incremental
/// marking begins or ends on this thread.
pub fn set_in_incremental_marking(value: bool) {
    IN_INCREMENTAL_MARKING.with(|flag| flag.set(value));
}

impl<T: DomObject> Drop for Dom<T> {
    fn drop(&mut self) {
        if IN_GC_SLICE.with(|flag| flag.get()) ||
            !IN_INCREMENTAL_MARKING.with(|flag| flag.get())
        {
            return;
        }
        // SATB pre-write barrier: removing a DOM edge during incremental
        // marking must shade the target grey or a black parent's removed
        // white child could be swept while still live. SpiderMonkey's
        // barrier internally no-ops unless marking is actually in progress,
        // so drops during sweeping/finalization are safe; the TLS flag is
        // purely a fast path. Over-marking from bitwise-copied Dom values
        // (ptr::read in MutDom::get) is conservative and correct.
        unsafe {
            let object = (*self.ptr.as_ptr()).reflector().get_jsobject().get();
            if !object.is_null() {
                js::jsapi::JS::IncrementalPreWriteBarrier(object);
            }
        }
    }
}

// Dom<T> is similar to Rc<T>, in that it's not always clear how to avoid double-counting.
// For now, we choose not to follow any such pointers.
impl<T: DomObject> MallocSizeOf for Dom<T> {
    fn size_of(&self, _ops: &mut MallocSizeOfOps) -> usize {
        0
    }
}

/// Compare by pointer address
impl<T: DomObject> PartialEq for Dom<T> {
    fn eq(&self, other: &Dom<T>) -> bool {
        self.ptr.as_ptr() == other.ptr.as_ptr()
    }
}

/// Compare by pointer address
impl<'a, T: DomObject> PartialEq<&'a T> for Dom<T> {
    fn eq(&self, other: &&'a T) -> bool {
        *self == Dom::from_ref(*other)
    }
}

impl<T: DomObject> Eq for Dom<T> {}

/// Hashes the pointer address
impl<T: DomObject> Hash for Dom<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ptr.as_ptr().hash(state)
    }
}

impl<T: DomObject> Clone for Dom<T> {
    #[inline]
    fn clone(&self) -> Self {
        assert_in_script();
        Dom { ptr: self.ptr }
    }
}

impl<T: DomObject> Dom<T> {
    /// Create a `Dom<T>` from a `&T`
    pub fn from_ref(obj: &T) -> Dom<T> {
        assert_in_script();
        Dom {
            ptr: ptr::NonNull::from(obj),
        }
    }

    /// Return a rooted version of this DOM object ([`DomRoot<T>`]) suitable for use on the stack.
    pub fn as_rooted(&self) -> DomRoot<T> {
        DomRoot::from_ref(self)
    }

    /// Return an unrooted version of this DOM object ([`UnrootedDom<T>`]) suitable for use on the
    /// stack which has the lifetime of the provided [`NoGC`] token.
    pub fn as_unrooted<'no_gc>(&self, no_gc: &'no_gc NoGC) -> UnrootedDom<'no_gc, T> {
        UnrootedDom::from_dom(self.clone(), no_gc)
    }

    pub fn as_ptr(&self) -> *const T {
        self.ptr.as_ptr()
    }
}

impl<T: DomObject> Deref for Dom<T> {
    type Target = T;

    fn deref(&self) -> &T {
        assert_in_script();
        // We can only have &Dom<T> from a rooted thing, so it's safe to deref
        // it to &T.
        unsafe { &*self.ptr.as_ptr() }
    }
}

unsafe impl<T: DomObject> JSTraceable for Dom<T> {
    unsafe fn trace(&self, tracer: *mut JSTracer) {
        let trace_info = if cfg!(debug_assertions) {
            std::any::type_name::<T>()
        } else {
            "DOM object on heap"
        };
        unsafe {
            let reflector = (*self.ptr.as_ptr()).reflector();
            if reflector.get_jsobject().is_null() {
                crate::reflector::trace_unwrapped_owner_doc(
                    tracer,
                    self.ptr.as_ptr() as *const std::ffi::c_void,
                    reflector.proto_id(),
                );
            } else {
                trace_reflector(tracer, trace_info, reflector);
            }
        }
    }
}

/// A traced reference to a DOM object that may not be reflected yet.
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub struct MaybeUnreflectedDom<T> {
    ptr: ptr::NonNull<T>,
}

impl<T> MaybeUnreflectedDom<T>
where
    T: DomObject + PrototypeInitializer + HasPrototype,
{
    /// Create a new MaybeUnreflectedDom value from the given boxed DOM object.
    pub fn from_box(mut value: Box<T>) -> Self {
        value.set_proto_id(T::PROTOTYPE_ID);
        Self {
            ptr: Box::leak(value).into(),
        }
    }

    /// Create a new MaybeUnreflectedDom value from the given RCed DOM object.
    pub fn from_rc(mut value: Rc<T>) -> Self {
        Rc::get_mut(&mut value)
            .expect("Could not set reflector")
            .set_proto_id(T::PROTOTYPE_ID);
        Self {
            ptr: ptr::NonNull::new(Rc::into_raw(value) as *mut T).unwrap(),
        }
    }
}

impl<T> Root<MaybeUnreflectedDom<T>>
where
    T: DomObject,
{
    pub fn as_ptr(&self) -> *const T {
        self.value.ptr.as_ptr()
    }
}

impl<T> Root<MaybeUnreflectedDom<T>>
where
    T: MutDomObject,
{
    /// Treat the given JS object as the reflector of this unreflected object.
    ///
    /// # Safety
    /// obj must point to a valid, non-null JS object.
    pub unsafe fn reflect_with(self, obj: *mut JSObject) -> DomRoot<T> {
        let ptr = self.as_ptr();
        drop(self);
        let root = DomRoot::from_ref(unsafe { &*ptr });
        unsafe { root.init_reflector::<T>(obj) };
        root
    }
}

/// A rooted reference to a DOM object.
pub type DomRoot<T> = Root<Dom<T>>;

impl<T: Castable> DomRoot<T> {
    /// Cast a DOM object root upwards to one of the interfaces it derives from.
    pub fn upcast<U>(root: DomRoot<T>) -> DomRoot<U>
    where
        U: Castable,
        T: DerivedFrom<U>,
    {
        unsafe { mem::transmute::<DomRoot<T>, DomRoot<U>>(root) }
    }

    /// Cast a DOM object root downwards to one of the interfaces it might implement.
    pub fn downcast<U>(root: DomRoot<T>) -> Option<DomRoot<U>>
    where
        U: DerivedFrom<T>,
    {
        if root.is::<U>() {
            Some(unsafe { mem::transmute::<DomRoot<T>, DomRoot<U>>(root) })
        } else {
            None
        }
    }
}

impl<T: DomObject> DomRoot<T> {
    /// Generate a new root from a reference
    pub fn from_ref(unrooted: &T) -> DomRoot<T> {
        unsafe { DomRoot::new(Dom::from_ref(unrooted)) }
    }

    /// Create a traced version of this rooted object.
    ///
    /// # Safety
    ///
    /// This should never be used to create on-stack values. Instead these values should always
    /// end up as members of other DOM objects.
    pub fn as_traced(&self) -> Dom<T> {
        Dom::from_ref(self)
    }

    /// Return an unrooted version of this DOM object ([`UnrootedDom<T>`]) suitable for use on the
    /// stack which has the lifetime of the provided [`NoGC`] token.
    pub fn as_unrooted<'no_gc>(&self, no_gc: &'no_gc NoGC) -> UnrootedDom<'no_gc, T> {
        self.value.as_unrooted(no_gc)
    }
}

impl<T> MallocSizeOf for DomRoot<T>
where
    T: DomObject + MallocSizeOf,
{
    fn size_of(&self, _ops: &mut MallocSizeOfOps) -> usize {
        0
    }
}

impl<T> PartialEq for DomRoot<T>
where
    T: DomObject,
{
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: DomObject> Eq for DomRoot<T> {}

impl<T: DomObject> Hash for DomRoot<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<T> Clone for DomRoot<T>
where
    T: DomObject,
{
    fn clone(&self) -> DomRoot<T> {
        DomRoot::from_ref(self)
    }
}

unsafe impl<T> JSTraceable for DomRoot<T>
where
    T: DomObject,
{
    unsafe fn trace(&self, _: *mut JSTracer) {
        // Already traced.
    }
}

/// A rooting mechanism for reflectors on the stack.
/// LIFO is not required.
///
/// See also [*Exact Stack Rooting - Storing a GCPointer on the CStack*][cstack].
///
/// [cstack]: https://developer.mozilla.org/en-US/docs/Mozilla/Projects/SpiderMonkey/Internals/GC/Exact_Stack_Rooting
pub struct RootCollection {
    roots: UnsafeCell<Vec<*const dyn JSTraceable>>,
    /// Side index mapping a rooted object's data pointer to the position of
    /// its LAST occurrence in `roots` (mirroring `rposition` semantics; the
    /// same object can be rooted multiple times). This makes the common
    /// unroot lookup O(1): without it, dropping thousands of simultaneously
    /// rooted objects in non-LIFO order is quadratic in the number of roots —
    /// xpath evaluation over large node sets wedged script threads for
    /// minutes this way (aol.com never completing load, sec1zt298).
    indices: UnsafeCell<rustc_hash::FxHashMap<usize, (usize, usize)>>,
}

impl RootCollection {
    /// Create an empty collection of roots
    #[expect(clippy::new_without_default)]
    pub fn new() -> RootCollection {
        RootCollection {
            roots: UnsafeCell::new(Vec::with_capacity(256)),
            indices: UnsafeCell::new(rustc_hash::FxHashMap::default()),
        }
    }

    /// Starts tracking a trace object.
    unsafe fn root(&self, object: *const dyn JSTraceable) {
        assert_in_script();
        unsafe {
            let roots = &mut *self.roots.get();
            let idx = roots.len();
            roots.push(object);
            let entry = (*self.indices.get())
                .entry(object as *const () as usize)
                .or_insert((0, 0));
            entry.0 += 1;
            entry.1 = idx;
        }
    }

    /// Stops tracking a trace object, asserting if it isn't found.
    unsafe fn unroot(&self, object: *const dyn JSTraceable) {
        assert_in_script();
        let roots = unsafe { &mut *self.roots.get() };
        let indices = unsafe { &mut *self.indices.get() };
        let key = object as *const () as usize;
        // Fast path: the side index records SOME live occurrence position for
        // singly-rooted objects (the overwhelmingly common case), making
        // unroot O(1). Without it, dropping thousands of simultaneously
        // rooted objects in non-LIFO order is quadratic in the number of
        // roots — xpath evaluation over large node sets wedged script
        // threads for minutes this way (aol.com, sec1zt298). For multiply-
        // rooted objects the position is unknown (usize::MAX sentinel) and
        // we fall back to the linear scan.
        let fast_idx = match indices.get(&key) {
            Some(&(_, pos))
                if pos != usize::MAX
                    && pos < roots.len()
                    && std::ptr::addr_eq(roots[pos] as *const (), object as *const ()) =>
            {
                Some(pos)
            },
            _ => None,
        };
        let idx = match fast_idx {
            Some(pos) => Some(pos),
            None => roots
                .iter()
                .rposition(|r| std::ptr::addr_eq(*r as *const (), object as *const ())),
        };
        match idx {
            Some(idx) => {
                // Partial inlining of `Vec::swap_remove` to avoid having to read and return the value since
                // we don't care about it, doing less work in our case.
                // SAFETY: the copy source and destination are derived from valid positions in the vector.
                let len = roots.len() - 1;
                unsafe {
                    if len != idx {
                        let base_ptr = roots.as_mut_ptr();
                        ptr::copy_nonoverlapping(base_ptr.add(len), base_ptr.add(idx), 1);
                        // The element moved from the end into `idx`; if the
                        // side index tracks the occurrence that was at the
                        // end, update its position.
                        let moved_key = roots[idx] as *const () as usize;
                        if let Some(moved_entry) = indices.get_mut(&moved_key) {
                            if moved_entry.1 == len {
                                moved_entry.1 = idx;
                            }
                        }
                    }
                    roots.set_len(len);
                }
                // Bookkeep the removed occurrence: decrement the count; when
                // the object is still rooted elsewhere we no longer know a
                // live position for it (the tracked one may be the one just
                // removed), so invalidate to the scan sentinel.
                if let Some(entry) = indices.get_mut(&key) {
                    entry.0 -= 1;
                    if entry.0 == 0 {
                        indices.remove(&key);
                    } else {
                        // The object is still rooted elsewhere. Keep the
                        // tracked position if it verifiably still holds this
                        // object (it may have been updated by the swap fixup
                        // above); otherwise invalidate to the scan sentinel.
                        let pos = entry.1;
                        let valid = pos != usize::MAX
                            && pos < roots.len()
                            && std::ptr::addr_eq(roots[pos] as *const (), object as *const ());
                        if !valid {
                            entry.1 = usize::MAX;
                        }
                    }
                }
            },
            None => panic!("Can't remove a root that was never rooted!"),
        }
    }
}

thread_local!(static STACK_ROOTS: RootCollection =  RootCollection::new());

/// Returns true if `ptr` is currently rooted in this thread's `STACK_ROOTS` (O(1) lookup).
pub fn is_stack_rooted(ptr: *const std::ffi::c_void) -> bool {
    let key = ptr as usize;
    STACK_ROOTS.with(|collection| {
        let indices = unsafe { &*collection.indices.get() };
        indices.contains_key(&key)
    })
}

/// SM Callback that traces the rooted reflectors
///
/// # Safety
/// tracer must point to a valid, non-null JS tracer object.
pub unsafe fn trace_roots(tracer: *mut JSTracer) {
    trace!("tracing stack roots");
    STACK_ROOTS.with(|collection| {
        let collection = unsafe { &*collection.roots.get() };
        for root in collection {
            unsafe {
                (**root).trace(tracer);
            }
        }
    });
}

/// Get a slice of references to DOM objects.
pub trait DomSlice<T>
where
    T: JSTraceable + DomObject,
{
    /// Returns the slice of `T` references.
    fn as_ref_slice(&self) -> &[&T];
}

impl<T> DomSlice<T> for [Dom<T>]
where
    T: JSTraceable + DomObject,
{
    #[inline]
    fn as_ref_slice(&self) -> &[&T] {
        let _ = mem::transmute::<Dom<T>, &T>;
        unsafe { &*(self as *const [Dom<T>] as *const [&T]) }
    }
}

/// Returns a handle to a Heap member of a reflected DOM object.
/// The provided callback acts as a projection of the rooted-ness of
/// the provided DOM object; it must return a reference to a Heap
/// member of the DOM object.
pub fn rooted_heap_handle<'a, T: DomObject, U: GCMethods + Copy>(
    object: &'a T,
    f: impl Fn(&'a T) -> &'a Heap<U>,
) -> Handle<'a, U> {
    // SAFETY: Heap::handle is safe to call when the Heap is a member
    //   of a rooted object. Our safety invariants for DOM objects
    //   ensure that a &T is obtained via a root of T.
    unsafe { Handle::from_raw(f(object).handle()) }
}
