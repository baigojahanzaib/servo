/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The script module mod contains common traits and structs
//! related to `type=module` for script thread or worker threads.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::ffi::CStr;
use std::fmt::Debug;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

use bytes::Bytes;
use encoding_rs::UTF_8;
use headers::{HeaderMapExt, ReferrerPolicy as ReferrerPolicyHeader};
use hyper_serde::Serde;
use js::context::JSContext;
use js::conversions::{ToJSValConvertible, jsstr_to_string};
use js::gc::{HandleObject, MutableHandleValue};
use js::jsapi::{
    CallArgs, ColumnNumberOneOrigin, GetFunctionNativeReserved, GetModuleLoadHook,
    Handle as RawHandle, HandleValue as RawHandleValue, Heap, JS_GetFunctionObject,
    JSContext as RawJSContext, JSObject, JSPROP_ENUMERATE, JSRuntime, JSScript, ModuleType,
    SetFunctionNativeReserved, SetModuleLoadHook, SetModuleMetadataHook, SetModulePrivate,
    SetScriptPrivateReferenceHooks, Value,
};
use js::jsval::{JSVal, ObjectValue, PrivateValue, UndefinedValue};
use js::realm::CurrentRealm;
use js::rust::wrappers2::{
    CompileJsonModule1, CompileModule1, CreateDefaultExportSyntheticModule,
    DefineFunctionWithReserved, GetModuleRequestSpecifier, JS_ClearPendingException,
    JS_DefineProperty4, JS_GetModulePrivate, JS_GetPendingException, JS_NewStringCopyN,
};
use js::jsapi::InstantiateOptions;
use js::jsapi::JS::ReadOnlyCompileOptions;
use js::jsapi::JS::PrepareForInstantiate;
use js::offthread::{FrontendContext, InstantiationStorage};
use js::rust::wrappers2::{CompileModuleScriptToStencil, InstantiateModuleStencil};
use js::rust::{Handle, HandleValue, Stencil, ToString, transform_str_to_source_text};
use mime::Mime;
use net_traits::blob_url_store::UrlWithBlobClaim;
use net_traits::mime_classifier::MimeClassifier;
use net_traits::policy_container::PolicyContainer;
use net_traits::request::{
    CredentialsMode, Destination, ParserMetadata, Referrer, RequestBuilder, RequestClient,
    RequestId, RequestMode,
};
use net_traits::{
    CoreResourceMsg, FetchMetadata, Metadata, NetworkError, ReferrerPolicy, ResourceFetchTiming,
};
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::DomObject;
use servo_config::pref;
use servo_base::generic_channel::GenericSend;
use servo_url::ServoUrl;

use crate::dom::bindings::codegen::Bindings::CSSStyleSheetBinding::{
    CSSStyleSheetInit, CSSStyleSheetMethods,
};
use crate::dom::bindings::codegen::UnionTypes::MediaListOrString;
use crate::dom::bindings::error::{ErrorToJsval, throw_dom_exception};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::{DOMString, USVString};
use crate::dom::bindings::trace::RootedTraceableBox;
use crate::dom::csp::{GlobalCspReporting, Violation};
use crate::dom::css::cssstylesheet::CSSStyleSheet;
use crate::dom::globalscope::GlobalScope;
use crate::dom::html::htmlscriptelement::substitute_with_local_script;
use crate::dom::performance::performanceresourcetiming::InitiatorType;
use crate::dom::promisenativehandler::Callback;
use crate::dom::types::{
    DedicatedWorkerGlobalScope, SharedWorkerGlobalScope, WorkerGlobalScope, WorkletGlobalScope,
};
use crate::dom::window::Window;
use crate::fetch::network_listener::{self, FetchResponseListener, ResourceTimingListener};
use crate::realms::enter_auto_realm;

// Windows note: the hardcoded link name below is the MSVC-mangled symbol
// (the itanium mangling only exists on unix-like targets; using it here makes
// the windows link fail with LNK2019). It must match the generated binding.
//
// The generated mozjs binding for CompileModuleScriptToStencil returns
// already_AddRefed<Stencil> directly. That is not ABI-safe: the C++ class is
// non-trivially-copyable, so native ABIs return it through a hidden memory
// output pointer while the small Rust repr(C) type is classified as a
// register return. Calling the same mangled symbol with an oversized repr(C)
// return forces the same memory-return classification on both sides; the
// initialized already_AddRefed occupies the first machine word on SysV and
// aarch64. This avoids needing a mozjs-internal C++ shim or vendoring mozjs.
#[cfg(target_os = "windows")]
#[repr(C)]
struct ModuleStencilAbiReturn {
    stencil: js::jsapi::already_AddRefed<js::jsapi::JS::Stencil>,
    _pad: [usize; 2],
}

#[cfg(target_os = "windows")]
#[expect(unsafe_code)]
unsafe extern "C" {
    #[link_name = "\u{1}?CompileModuleScriptToStencil@JS@@YA?AU?$already_AddRefed@UInitialStencilAndDelazifications@frontend@js@@@@PEAUJSContext@@AEBVReadOnlyCompileOptions@1@AEAV?$SourceText@TUtf8Unit@mozilla@@@1@@Z"]
    fn CompileModuleScriptToStencilAbi(
        cx: *mut js::jsapi::JSContext,
        options: *const js::jsapi::JS::ReadOnlyCompileOptions,
        src_buf: *mut js::jsapi::JS::SourceText<js::jsapi::mozilla::Utf8Unit>,
    ) -> ModuleStencilAbiReturn;
}

#[expect(unsafe_code)]
fn compile_module_script_to_stencil(
    cx: &mut JSContext,
    options: *const js::jsapi::JS::ReadOnlyCompileOptions,
    src_buf: *mut js::jsapi::JS::SourceText<js::jsapi::mozilla::Utf8Unit>,
) -> js::jsapi::already_AddRefed<js::jsapi::JS::Stencil> {
    // In non-debug Unix-like ABIs already_AddRefed is returned in registers:
    // its move constructor and destructor are trivial unless DEBUG is defined.
    // The ordinary binding is therefore correct outside Windows. MSVC still
    // uses a hidden return slot for this class, so Windows needs the oversized
    // return trick below.
    #[cfg(not(target_os = "windows"))]
    {
        unsafe { CompileModuleScriptToStencil(cx, options, src_buf) }
    }
    #[cfg(target_os = "windows")]
    {
        let cx = unsafe { cx.raw_cx() };
        unsafe { CompileModuleScriptToStencilAbi(cx, options, src_buf) }.stencil
    }
}
use crate::runtime::script_runtime::IntroductionType;
use crate::scripting::fetching_options::{BaseScript, ScriptFetchOptions};
use crate::scripting::import_map::{ImportMap, ReferringScript};
use crate::scripting::module_loading::{
    LoadState, host_load_imported_module, load_requested_modules,
};
use crate::runtime::script_runtime::servo_js_build_id;
use crate::scripting::bytecode_cache::{
    MIN_CODE_CACHE_BYTES, build_code_cache_validator, decode_stencil_with_fc,
    response_has_no_store, should_cache_script, spawn_background_stencil_encode,
};
use crate::scripting::module_source::into_module_source;
use crate::scripting::script_execution::{ScriptOptions, fill_compile_options};
use crate::tasks::task::NonSendTaskBox;
use crate::unminify::{ScriptSource, unminify_js};

#[derive(JSTraceable)]
pub(crate) struct ModuleObject(RootedTraceableBox<Heap<*mut JSObject>>);

impl ModuleObject {
    pub(crate) fn new(obj: HandleObject) -> ModuleObject {
        ModuleObject(RootedTraceableBox::from_box(Heap::boxed(obj.get())))
    }

    pub(crate) fn handle(&'_ self) -> HandleObject<'_> {
        self.0.handle()
    }
}

#[derive(JSTraceable)]
pub(crate) struct RethrowError(RootedTraceableBox<Heap<JSVal>>);

impl RethrowError {
    pub(crate) fn new(val: Box<Heap<JSVal>>) -> Self {
        Self(RootedTraceableBox::from_box(val))
    }

    #[expect(unsafe_code)]
    pub(crate) fn from_pending_exception(cx: &mut JSContext) -> Self {
        rooted!(&in(cx) let mut exception = UndefinedValue());
        assert!(unsafe { JS_GetPendingException(cx, exception.handle_mut()) });
        unsafe { JS_ClearPendingException(cx) };

        Self::new(Heap::boxed(exception.get()))
    }

    pub(crate) fn handle(&self) -> Handle<'_, JSVal> {
        self.0.handle()
    }
}

impl Debug for RethrowError {
    fn fmt(&self, fmt: &mut std::fmt::Formatter) -> Result<(), std::fmt::Error> {
        "RethrowError(...)".fmt(fmt)
    }
}

impl Clone for RethrowError {
    fn clone(&self) -> Self {
        Self(RootedTraceableBox::from_box(Heap::boxed(self.0.get())))
    }
}

pub(crate) type ModuleRequest = (ServoUrl, ModuleType);

#[derive(JSTraceable)]
pub(crate) enum ModuleStatus {
    #[expect(clippy::type_complexity)]
    Fetching(#[no_trace] Vec<Box<dyn FnOnce(&mut JSContext, Option<Rc<ModuleTree>>)>>),
    Loaded(Rc<ModuleTree>),
}

#[derive(Default, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_in_rc)]
pub(crate) struct ModuleTree {
    #[ignore_malloc_size_of = "mozjs"]
    record: DomRefCell<Option<Heap<*mut JSObject>>>,
    #[ignore_malloc_size_of = "mozjs"]
    parse_error: DomRefCell<Option<Heap<JSVal>>>,
    #[ignore_malloc_size_of = "mozjs"]
    rethrow_error: DomRefCell<Option<Heap<JSVal>>>,
}

/// Build [`InstantiateOptions`] from a compile-options pointer, mirroring
/// mozjs's `From<&OwningCompileOptionsWrapper>` (which the module path can't
/// use — its options are a `CompileOptionsWrapper`).
#[expect(unsafe_code)]
fn instantiate_options_from(ptr: *const ReadOnlyCompileOptions) -> InstantiateOptions {
    let options = unsafe { &*ptr };
    InstantiateOptions {
        skipFilenameValidation: options._base.skipFilenameValidation_,
        hideScriptFromDebugger: options._base.hideScriptFromDebugger_,
        deferDebugMetadata: options._base.deferDebugMetadata_,
        eagerDelazificationStrategy_: options._base.eagerDelazificationStrategy_,
        eagerBaselineStrategy_: options._base.eagerBaselineStrategy_,
    }
}

/// Bytecode-cache plan for a module script compile (sec-audit-pageload-effectiveness:
/// ES modules were 100% of github/MDN JS yet completely uncovered by the stencil
/// disk cache, which only the classic-script path used).
pub(crate) enum ModuleBytecode {
    /// Inline module scripts and cache-ineligible fetches: compile, never cache.
    Disabled,
    /// Compile from source; `Some(validator)` re-encodes and stores the stencil
    /// in the background when the warm-run heuristic admits the script.
    Miss { validator: Option<String> },
    /// Decode persisted XDR stencil bytes; transparently falls back to source
    /// compilation (purging the corrupt entry) when decoding fails.
    Hit { xdr: Vec<u8>, validator: String },
}

impl ModuleTree {
    fn set_record(&self, record: HandleObject) {
        *self.record.borrow_mut() = Some(Heap::default());
        self.record.borrow().as_ref().unwrap().set(record.get());
    }

    pub(crate) fn record(&self) -> Option<RootedTraceableBox<Heap<*mut JSObject>>> {
        (*self.record.borrow())
            .as_ref()
            .map(|record| RootedTraceableBox::from_box(Heap::boxed(record.get())))
    }

    fn set_parse_error(&self, error: HandleValue) {
        *self.parse_error.borrow_mut() = Some(Heap::default());
        self.parse_error.borrow().as_ref().unwrap().set(error.get());
    }

    pub(crate) fn parse_error(&self) -> Option<RethrowError> {
        (*self.parse_error.borrow())
            .as_ref()
            .map(|error| RethrowError::new(Heap::boxed(error.get())))
    }

    pub(crate) fn set_rethrow_error(&self, error: HandleValue) {
        *self.rethrow_error.borrow_mut() = Some(Heap::default());
        self.rethrow_error
            .borrow()
            .as_ref()
            .unwrap()
            .set(error.get());
    }

    pub(crate) fn rethrow_error(&self) -> Option<RethrowError> {
        (*self.rethrow_error.borrow())
            .as_ref()
            .map(|error| RethrowError::new(Heap::boxed(error.get())))
    }

    pub(crate) fn has_rethrow_error(&self) -> bool {
        self.rethrow_error.borrow().is_some()
    }

    #[expect(unsafe_code)]
    #[expect(clippy::too_many_arguments)]
    /// <https://html.spec.whatwg.org/multipage/#creating-a-javascript-module-script>
    fn create_a_javascript_module_script(
        cx: &mut CurrentRealm,
        source: Cow<'_, str>,
        global: &GlobalScope,
        url: &ServoUrl,
        options: ScriptFetchOptions,
        external: bool,
        line_number: u32,
        introduction_type: Option<&'static CStr>,
        bytecode: ModuleBytecode,
    ) -> Rc<ModuleTree> {
        // Step 2. Let script be a new module script that this algorithm will subsequently initialize.
        // Step 6. Set script's parse error and error to rethrow to null.
        let module = Rc::new(ModuleTree::default());

        let compile_options = fill_compile_options(
            cx,
            url.as_str(),
            ScriptOptions::empty(),
            introduction_type,
            line_number,
        );

        let mut module_source = ScriptSource {
            source,
            external,
            url,
        };
        if global.unminify_javascript() {
            unminify_js(&mut module_source);
        }
        let mut source = transform_str_to_source_text(&module_source.source);

        unsafe {
            // Step 7. Let result be ParseModule(source, settings's realm, script).
            // Stencil path (spec-eff-1, extended to modules): a cache hit decodes the
            // persisted XDR stencil instead of parsing; a miss compiles through
            // CompileModuleScriptToStencil so the stencil can be encoded to disk in
            // the background. Compile semantics are unchanged — the JSContext entry
            // points report parse errors as pending exceptions exactly like
            // CompileModule1, and instantiation is module-equivalent.
            let mut storage = InstantiationStorage::default();
            let mut decoded_stencil: Option<Stencil> = None;
            if let ModuleBytecode::Hit { ref xdr, .. } = bytecode {
                let fc = FrontendContext::new(None);
                let intro = introduction_type
                    .map(|cstr| cstr.as_ptr())
                    .unwrap_or(std::ptr::null());
                match decode_stencil_with_fc(&fc, xdr, intro) {
                    Ok(stencil)
                        if !stencil.is_null() &&
                            PrepareForInstantiate(*fc, *stencil, storage.as_mut_ptr()) =>
                    {
                        if std::env::var("FEATHER_BYTECODE_PROF").is_ok() {
                            eprintln!(
                                "[bytecode-cache] MODULE HIT decode url={} xdr_bytes={}",
                                url,
                                xdr.len()
                            );
                        }
                        decoded_stencil = Some(stencil);
                    },
                    ref err => {
                        if std::env::var("FEATHER_BYTECODE_PROF").is_ok() {
                            eprintln!(
                                "[bytecode-cache] MODULE CORRUPT url={} err={:?}",
                                url,
                                err.as_ref().err()
                            );
                        }
                        // Corrupt or unpreparable bytes: purge the entry and fall
                        // through to source compilation.
                        let _ = global.resource_threads().send(
                            CoreResourceMsg::DeleteCachedMetadata { url: url.clone() },
                        );
                    },
                }
            }

            // Stencil path enabled by default: the original wedge (compile
            // hanging on any module content) was the FFI return-ABI mismatch
            // pinned in sec-win36 — already_AddRefed<Stencil> returned by value
            // across the FFI boundary — which the per-platform shim in this file
            // now handles correctly. Verified end-to-end on windows: trivial
            // inline modules with static imports execute, and module-heavy
            // production sites complete with full hydration. SERVO_MODULE_STENCIL_OFF
            // remains as an escape hatch back to the direct compile path.
            #[allow(unused_mut)]
            let mut compiled_stencil: Option<Stencil> = None;
            rooted!(&in(cx) let mut module_script = {
                if std::env::var("SERVO_MODULE_STENCIL_OFF").is_ok() {
                    CompileModule1(cx, compile_options.ptr, &mut source)
                } else if let Some(stencil) = decoded_stencil.as_ref() {
                    compiled_stencil = None;
                    let instantiate_options = instantiate_options_from(compile_options.ptr);
                    InstantiateModuleStencil(
                        cx,
                        &instantiate_options,
                        **stencil,
                        storage.as_mut_ptr(),
                    )
                } else {
                    let raw = compile_module_script_to_stencil(cx, compile_options.ptr, &mut source);
                    let stencil = Stencil::from_raw(raw);
                    if stencil.is_null() {
                        compiled_stencil = None;
                        std::ptr::null_mut()
                    } else {
                        let instantiate_options = instantiate_options_from(compile_options.ptr);
                        // Same-thread compiled stencils have no prepared
                        // instantiation storage — the engine allocates during
                        // instantiation. Passing a default-constructed storage
                        // here crashes inside InstantiateModuleStencil
                        // (PreAllocateableGCArray::steal on unallocated arrays);
                        // nullptr is the correct same-thread sentinel.
                        let module_obj = InstantiateModuleStencil(
                            cx,
                            &instantiate_options,
                            *stencil,
                            std::ptr::null_mut(),
                        );
                        if !module_obj.is_null() {
                            // Fresh compile — maybe encode to the disk cache in the
                            // background. Never re-encode a decoded hit.
                            let validator = match &bytecode {
                                ModuleBytecode::Miss { validator } => validator.clone(),
                                ModuleBytecode::Hit { validator, .. } => Some(validator.clone()),
                                ModuleBytecode::Disabled => None,
                            };
                            if let Some(validator) = validator {
                                let sender = global.resource_threads().clone();
                                let store_url = url.clone();
                                spawn_background_stencil_encode(
                                    *stencil,
                                    url.as_str().to_owned(),
                                    move |xdr_bytes| {
                                        let _ = sender.send(CoreResourceMsg::StoreCachedMetadata {
                                            url: store_url,
                                            validator,
                                            build_id: servo_js_build_id().to_vec(),
                                            data: xdr_bytes,
                                        });
                                    },
                                );
                            }
                        }
                        compiled_stencil = Some(stencil);
                        module_obj
                    }
                }
            });
            // The compiled stencil must outlive instantiation; keep it alive to here.
            drop(compiled_stencil);

            // Step 8. If result is a list of errors, then:
            if module_script.is_null() {
                warn!("fail to compile module script of {}", url);

                // Step 8.1. Set script's parse error to result[0].
                let exception = RethrowError::from_pending_exception(cx);
                module.set_parse_error(exception.handle());

                // Step 8.2. Return script.
                return module;
            }

            // Step 3. Set script's settings object to settings.
            // Note: In order to avoid a cyclic root, the settings object is not stored. It is
            // fetched when necessary via the SpiderMonkey API.
            // Step 4. Set script's base URL to baseURL.
            // Step 5. Set script's fetch options to options.
            let module_script_data = Rc::new(BaseScript::new(url.clone(), options));

            SetModulePrivate(
                module_script.get(),
                &PrivateValue(Rc::into_raw(module_script_data) as *const _),
            );

            // Step 9. Set script's record to result.
            module.set_record(module_script.handle());
        }

        // Step 10. Return script.
        module
    }

    /// Instantiate a module script from an off-thread compilation result.
    /// Mirrors the instantiation half of `create_a_javascript_module_script`
    /// exactly, with two deliberate differences: the instantiation storage is
    /// the one prepared off-thread (not the nullptr same-thread sentinel), and
    /// compile errors surface through the frontend-error conversion machinery
    /// (they were reported to the FrontendContext, not the runtime), following
    /// the classic-script `from_stencil` precedent.
    #[expect(unsafe_code)]
    fn create_module_script_from_offthread(
        cx: &mut CurrentRealm,
        compilation_result: js::offthread::CompilationResult,
        global: &GlobalScope,
        url: &ServoUrl,
        options: ScriptFetchOptions,
    ) -> Rc<ModuleTree> {
        use js::jsapi::JS::{ConvertFrontendErrorsToRuntimeErrors, HadFrontendErrors};

        let module = Rc::new(ModuleTree::default());
        let js::offthread::CompilationResult {
            stencil,
            mut storage,
            fc,
            compile_options,
        } = compilation_result;

        match stencil {
            Some(stencil) => {
                debug_assert!(!stencil.is_null());
                let instantiate_options = instantiate_options_from(compile_options.read_only() as *const _);
                rooted!(&in(cx) let module_script = unsafe {
                    InstantiateModuleStencil(
                        cx,
                        &instantiate_options,
                        *stencil,
                        storage.as_mut_ptr(),
                    )
                });
                // The compiled stencil must outlive instantiation.
                drop(stencil);

                if module_script.is_null() {
                    warn!("fail to instantiate off-thread module stencil of {}", url);
                    let exception = RethrowError::from_pending_exception(cx);
                    module.set_parse_error(exception.handle());
                    return module;
                }

                let module_script_data = Rc::new(BaseScript::new(url.clone(), options));
                unsafe {
                    SetModulePrivate(
                        module_script.get(),
                        &PrivateValue(Rc::into_raw(module_script_data) as *const _),
                    );
                }
                module.set_record(module_script.handle());
            },
            None => {
                // Compile failed on the frontend context: convert the frontend
                // errors onto the runtime so parse-error semantics match the
                // synchronous path exactly.
                debug_assert!(unsafe { HadFrontendErrors(*fc) });
                unsafe {
                    ConvertFrontendErrorsToRuntimeErrors(unsafe { cx.raw_cx() }, *fc, compile_options.read_only())
                };
                let exception = RethrowError::from_pending_exception(cx);
                module.set_parse_error(exception.handle());
                return module;
            },
        }

        module
    }

    #[expect(unsafe_code)]
    /// <https://html.spec.whatwg.org/multipage/#creating-a-json-module-script>
    fn create_a_json_module_script(
        cx: &mut CurrentRealm,
        source: &str,
        url: &ServoUrl,
        introduction_type: Option<&'static CStr>,
    ) -> Rc<ModuleTree> {
        // Step 1. Let script be a new module script that this algorithm will subsequently initialize.
        // Step 4. Set script's parse error and error to rethrow to null.
        let module = Rc::new(ModuleTree::default());

        // Step 2. Set script's settings object to settings.
        // Step 3. Set script's base URL and fetch options to null.
        // Note: We don't need to call `SetModulePrivate` for json scripts

        let compile_options = fill_compile_options(
            cx,
            url.as_str(),
            ScriptOptions::empty(),
            introduction_type,
            1, // line_number
        );

        let mut source = transform_str_to_source_text(source);

        // Step 5. Let result be ParseJSONModule(source).
        rooted!(&in(cx) let module_script = unsafe { CompileJsonModule1(cx, compile_options.ptr, &mut source) });

        // If this throws an exception, catch it, and set script's parse error to that exception, and return script.
        if module_script.is_null() {
            warn!("fail to compile module script of {}", url);

            let exception = RethrowError::from_pending_exception(cx);
            module.set_parse_error(exception.handle());
            return module;
        }

        // Step 6. Set script's record to result.
        module.set_record(module_script.handle());

        // Step 7. Return script.
        module
    }

    #[expect(unsafe_code)]
    /// <https://html.spec.whatwg.org/multipage/#creating-a-css-module-script>
    fn create_a_css_module_script(
        cx: &mut CurrentRealm,
        source: &str,
        global: &GlobalScope,
        url: ServoUrl,
    ) -> Rc<ModuleTree> {
        // Step 1. Let script be a new module script that this algorithm will subsequently initialize.
        // Step 4. Set script's parse error and error to rethrow to null.
        let script = Rc::new(ModuleTree::default());

        // Step 2. Set script's settings object to settings.
        // Step 3. Set script's base URL and fetch options to null.
        // Note: We don't need to call `SetModulePrivate` for css modules.

        // Step 5. Let sheet be the result of running the steps to create a constructed
        // CSSStyleSheet with an empty dictionary as the argument.
        let dictionary = CSSStyleSheetInit {
            baseURL: Some(url.into_string().into()),
            disabled: false,
            media: MediaListOrString::String(DOMString::new()),
        };
        let sheet = CSSStyleSheet::Constructor(cx, global.as_window(), None, &dictionary);

        // Step 6. Run the steps to synchronously replace the rules of a CSSStyleSheet on sheet
        // given source.
        if let Err(error) = sheet.ReplaceSync(cx, USVString::from(source.to_owned())) {
            // If this throws an exception, catch it, and set script's parse error to that exception,
            // and return script.
            rooted!(&in(cx) let mut exception = UndefinedValue());
            error.to_jsval(cx, global, exception.handle_mut());

            script.set_parse_error(exception.handle());
            return script;
        }

        // Step 7. Set script's record to the result of CreateDefaultExportSyntheticModule(sheet).
        rooted!(&in(cx) let sheet = ObjectValue(sheet.reflector().get_jsobject().get()));
        rooted!(&in(cx) let module_script = unsafe { CreateDefaultExportSyntheticModule(cx, sheet.handle()) });
        script.set_record(module_script.handle());

        // Step 8. Return script.
        script
    }

    #[expect(unsafe_code)]
    /// <https://html.spec.whatwg.org/multipage/#creating-a-text-module-script>
    fn create_a_text_module_script(cx: &mut CurrentRealm, source: &str) -> Rc<ModuleTree> {
        // Step 1. Let script be a new module script that this algorithm will subsequently initialize.
        // Step 4. Set script's parse error and error to rethrow to null.
        let script = Rc::new(ModuleTree::default());

        // Step 2. Set script's settings object to settings.
        // Step 3. Set script's base URL and fetch options to null.
        // Note: We don't need to call `SetModulePrivate` for text modules.

        // Step 5. Let result be CreateTextModule(text).
        rooted!(&in(cx) let mut text = UndefinedValue());
        source.to_jsval(cx, text.handle_mut());
        rooted!(&in(cx) let result = unsafe { CreateDefaultExportSyntheticModule(cx, text.handle()) });

        // Step 6. Set script's record to result.
        script.set_record(result.handle());

        // Step 7. Return script.
        script
    }
}

#[derive(JSTraceable, MallocSizeOf)]
pub(crate) struct ModuleHandler {
    #[ignore_malloc_size_of = "Measuring trait objects is hard"]
    task: DomRefCell<Option<Box<dyn NonSendTaskBox>>>,
}

impl ModuleHandler {
    pub(crate) fn new_boxed(task: Box<dyn NonSendTaskBox>) -> Box<dyn Callback> {
        Box::new(Self {
            task: DomRefCell::new(Some(task)),
        })
    }
}

impl Callback for ModuleHandler {
    fn callback(&self, cx: &mut CurrentRealm, _v: HandleValue) {
        let task = self.task.borrow_mut().take().unwrap();
        task.run_box(cx);
    }
}

/// The context required for asynchronously loading an external module script source.
/// Shared tail of module fetch completion: insert the finished script into
/// the module map and run pending callbacks. Used by both the synchronous
/// path and the off-thread compile continuation.
fn finish_module_load(
    cx: &mut JSContext,
    global: &GlobalScope,
    module_request: ModuleRequest,
    module_script: Option<Rc<ModuleTree>>,
) {
    let callbacks = global.with_module_map(|module_map| {
        match module_map
            .safe_borrow_mut(cx)
            .entry(module_request)
        {
            Entry::Occupied(mut entry) => {
                let old_value = match module_script.as_ref() {
                    None => entry.remove(),
                    Some(module_script) => {
                        entry.insert(ModuleStatus::Loaded(module_script.clone()))
                    },
                };

                match old_value {
                    ModuleStatus::Loaded(_) => None,
                    ModuleStatus::Fetching(callbacks) => Some(callbacks),
                }
            },
            Entry::Vacant(_) => None,
        }
    });

    if let Some(callbacks) = callbacks {
        for callback in callbacks {
            (callback)(cx, module_script.clone());
        }
    } else {
        error!("Processing response for a non pending module request");
    }
}

struct ModuleContext {
    /// The response body received to date.
    data: Vec<u8>,
    /// The response metadata received to date.
    metadata: Option<Metadata>,
    /// Url and type of the requested module.
    module_request: ModuleRequest,
    /// Options for the current script fetch
    options: ScriptFetchOptions,
    /// Indicates whether the request failed, and why
    status: Result<(), NetworkError>,
    /// `introductionType` value to set in the `CompileOptionsWrapper`.
    introduction_type: Option<&'static CStr>,
    /// <https://html.spec.whatwg.org/multipage/#policy-container>
    policy_container: Option<Arc<PolicyContainer>>,
}

impl FetchResponseListener for ModuleContext {
    // TODO(cybai): Perhaps add custom steps to perform fetch here?
    fn process_request_body(&mut self, _: &GlobalScope, _: RequestId) {}

    fn process_response(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        metadata: Result<FetchMetadata, NetworkError>,
    ) {
        self.metadata = metadata.ok().map(Into::into);

        self.status = network_listener::check_response_status(self.metadata.as_ref());
    }

    fn process_response_chunk(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        chunk: Bytes,
    ) {
        if self.status.is_ok() {
            self.data.extend_from_slice(&chunk);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#fetch-a-single-module-script>
    /// Step 13
    fn process_response_eof(
        mut self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _: RequestId,
        response: Result<(), NetworkError>,
        timing: ResourceFetchTiming,
    ) {
        let (_url, module_type) = &self.module_request;

        if !global.is::<WorkletGlobalScope>() {
            network_listener::submit_timing(cx, global, &self, &response, &timing);
        }

        // Step 1. If any of the following are true: bodyBytes is null or failure; or response's
        // status is not an ok status, then:
        if let (Err(error), _) | (_, Err(error)) = (response.as_ref(), self.status.as_ref()) {
            error!("Fetching module script failed {:?}", error);
            // Step 1.1. Let callbacks be moduleMap[(url, moduleType)].
            // Step 1.2. Remove moduleMap[(url, moduleType)].
            let Some(ModuleStatus::Fetching(callbacks)) = global.with_module_map(|module_map| {
                module_map.safe_borrow_mut(cx).remove(&self.module_request)
            }) else {
                return error!("Processing response for a non pending module request");
            };

            // Step 1.3. For each callback of callbacks: run callback given null.
            for callback in callbacks {
                (callback)(cx, None);
            }

            // Step 1.4. Return.
            return;
        }

        let metadata = self.metadata.take().unwrap();

        // The processResponseConsumeBody steps defined inside
        // [run a worker](https://html.spec.whatwg.org/multipage/#run-a-worker)
        if let Some(policy_container) = self.policy_container {
            let workerscope = global.downcast::<WorkerGlobalScope>().expect(
                "We only need a policy container when initializing a worker's globalscope.",
            );
            workerscope.process_response_for_workerscope(&metadata, &policy_container);
        }

        let response_headers = metadata.headers;
        let cached_code_metadata = metadata.cached_code_metadata;
        let final_url = metadata.final_url;

        // Step 2. Let mimeType be the result of extracting a MIME type from response's header list.
        let mime_type: Option<Mime> = metadata.content_type.map(Serde::into_inner).map(Into::into);

        // Step 3. Let moduleScript be null.
        let mut module_script = None;

        // Step 4. Let referrerPolicy be the result of parsing the `Referrer-Policy` header given response. [REFERRERPOLICY]
        let referrer_policy = response_headers
            .as_ref()
            .and_then(|headers| headers.typed_get::<ReferrerPolicyHeader>())
            .into();

        // Step 5. If referrerPolicy is not the empty string, set options's referrer policy to referrerPolicy.
        if referrer_policy != ReferrerPolicy::EmptyString {
            self.options.referrer_policy = referrer_policy;
        }

        let mut realm = enter_auto_realm(cx, global);
        let cx = &mut realm.current_realm();

        // TODO Step 6. If mimeType's essence is "application/wasm" and moduleType is "javascript-or-wasm", then set
        // moduleScript to the result of creating a WebAssembly module script given bodyBytes, settingsObject, response's URL, and options.

        // Step 7.1: Decode UTF-8 in the consuming branch. JS cache validation
        // still uses the original response bytes before BOM removal or replacement.
        match (module_type, mime_type) {
            // Step 7.2. If moduleType is "text", then set moduleScript to the result of creating a
            // text module script given sourceText and settingsObject.
            (ModuleType::Text, _) => {
                let (source_text, _) = UTF_8.decode_with_bom_removal(&self.data);
                module_script = Some(ModuleTree::create_a_text_module_script(cx, &source_text));
            },
            // Step 7.3. If mimeType is a JavaScript MIME type and moduleType is
            // "javascript-or-wasm", then set moduleScript to the result of creating a JavaScript
            // module script given sourceText, settingsObject, response's URL, and options.
            (ModuleType::JavaScript, Some(mime)) if MimeClassifier::is_javascript(&mime) => {
                let local_script_dir = global
                    .downcast::<Window>()
                    .and_then(|window| window.local_script_source().as_deref());

                let bytecode_plan = {
                    let headers_ref = response_headers.as_ref().map(|serde| &serde.0);
                    let persistent_disk_cache_active =
                        !pref!(network_http_disk_cache).is_empty() &&
                            !servo_config::opts::get().storage_directory.is_none();
                    let eligible = pref!(dom_script_bytecode_cache_enabled) &&
                        persistent_disk_cache_active &&
                        local_script_dir.is_none() &&
                        self.data.len() >= MIN_CODE_CACHE_BYTES &&
                        matches!(final_url.scheme(), "http" | "https") &&
                        !response_has_no_store(headers_ref);
                    if !eligible {
                        ModuleBytecode::Disabled
                    } else {
                        // Modules are always UTF-8 per spec; module compile options
                        // are the empty ScriptOptions set below.
                        let validator = build_code_cache_validator(
                            headers_ref,
                            &self.data,
                            "UTF-8",
                            ScriptOptions::empty(),
                            true,
                        );
                        if std::env::var("FEATHER_BYTECODE_PROF").is_ok() {
                            eprintln!(
                                "[bytecode-cache] MODULE PLAN url={} cached_present={} validator={}",
                                final_url,
                                cached_code_metadata.is_some(),
                                &validator[..validator.len().min(80)]
                            );
                        }
                        match cached_code_metadata {
                            Some(cached)
                                if cached.build_id.as_slice() == servo_js_build_id() &&
                                    cached.validator == validator =>
                            {
                                ModuleBytecode::Hit {
                                    xdr: cached.data,
                                    validator,
                                }
                            },
                            Some(_) => {
                                // Stale entry (validator/build mismatch): purge so a
                                // corrupt-on-disk loop can't form, then treat as miss.
                                let _ = global.resource_threads().send(
                                    CoreResourceMsg::DeleteCachedMetadata {
                                        url: final_url.clone(),
                                    },
                                );
                                ModuleBytecode::Miss {
                                    validator: should_cache_script(
                                        final_url.as_str(),
                                        self.data.len(),
                                    )
                                    .then_some(validator),
                                }
                            },
                            None => ModuleBytecode::Miss {
                                validator: should_cache_script(
                                    final_url.as_str(),
                                    self.data.len(),
                                )
                                .then_some(validator),
                            },
                        }
                    }
                };

                let offthread = pref!(js_offthread_module_compile_enabled) &&
                    !matches!(bytecode_plan, ModuleBytecode::Hit { .. });
                let mut source_text = if offthread {
                    Cow::Owned(into_module_source(self.data))
                } else {
                    UTF_8.decode_with_bom_removal(&self.data).0
                };
                if let Some(directory) = local_script_dir {
                    substitute_with_local_script(directory, &mut source_text, &final_url);
                }
                if offthread {
                    // Off-thread compile fork: compile the module on a worker
                    // thread and complete the load when it finishes. The module
                    // map insertion and pending callbacks run in the completion
                    // task instead of inline — semantically transparent because
                    // module loading is already task-async per spec.
                    let compile_options = fill_compile_options(
                        cx,
                        final_url.as_str(),
                        ScriptOptions::empty(),
                        self.introduction_type,
                        1,
                    );
                    let validator = match &bytecode_plan {
                        ModuleBytecode::Miss { validator } => validator.clone(),
                        _ => None,
                    };
                    let on_encoded = validator.map(|validator| {
                        let sender = global.resource_threads().clone();
                        let store_url = final_url.clone();
                        move |xdr_bytes: Vec<u8>| {
                            let _ = sender.send(CoreResourceMsg::StoreCachedMetadata {
                                url: store_url,
                                validator,
                                build_id: servo_js_build_id().to_vec(),
                                data: xdr_bytes,
                            });
                        }
                    });
                    let module_request = self.module_request.clone();
                    let fetch_options = self.options;
                    let trusted_global = crate::dom::bindings::refcounted::Trusted::new(global);
                    let task_source = global.task_manager().networking_task_source().to_sendable();
                    let url_for_log = final_url.as_str().to_owned();
                    let url_for_task = final_url.clone();
                    let source_owned = Arc::new(source_text.into_owned());
                    crate::scripting::bytecode_cache::compile_module_to_stencil_offthread_and_cache(
                        compile_options.ptr as *const _,
                        source_owned,
                        url_for_log,
                        on_encoded,
                        move |result| {
                            task_source.queue(task!(instantiate_offthread_module: move |cx| {
                                let global = trusted_global.root();
                                let mut realm = enter_auto_realm(cx, &*global);
                                let cx = &mut realm.current_realm();
                                let module_script = Some(
                                    ModuleTree::create_module_script_from_offthread(
                                        cx,
                                        result,
                                        &global,
                                        &url_for_task,
                                        fetch_options,
                                    ),
                                );
                                finish_module_load(
                                    cx,
                                    &global,
                                    module_request,
                                    module_script,
                                );
                            }));
                            None
                        },
                    );
                    return;
                }

                module_script = Some(ModuleTree::create_a_javascript_module_script(
                    cx,
                    source_text,
                    global,
                    &final_url,
                    self.options,
                    true,
                    1,
                    self.introduction_type,
                    bytecode_plan,
                ));
            },
            // Step 7.4. If the MIME type essence of mimeType is "text/css" and moduleType is "css",
            // then set moduleScript to the result of creating a CSS module script given sourceText
            // and settingsObject.
            (ModuleType::CSS, Some(mime)) if MimeClassifier::is_css(&mime) => {
                let (source_text, _) = UTF_8.decode_with_bom_removal(&self.data);
                module_script = Some(ModuleTree::create_a_css_module_script(
                    cx,
                    &source_text,
                    global,
                    final_url.clone(),
                ));
            },
            // Step 7.5. If mimeType is a JSON MIME type and moduleType is "json", then set
            // moduleScript to the result of creating a JSON module script given sourceText and settingsObject.
            (ModuleType::JSON, Some(mime)) if MimeClassifier::is_json(&mime) => {
                let (source_text, _) = UTF_8.decode_with_bom_removal(&self.data);
                module_script = Some(ModuleTree::create_a_json_module_script(
                    cx,
                    &source_text,
                    &final_url,
                    self.introduction_type,
                ));
            },
            _ => {},
        }

        // Steps 9-10. Insert into the module map and run pending callbacks.
        finish_module_load(cx, global, self.module_request.clone(), module_script);
    }

    fn process_csp_violations(
        &mut self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _request_id: RequestId,
        violations: Vec<Violation>,
    ) {
        if let Some(scope) = global.downcast::<DedicatedWorkerGlobalScope>() {
            scope.report_csp_violations(violations);
        } else if let Some(scope) = global.downcast::<SharedWorkerGlobalScope>() {
            scope.report_csp_violations(violations);
        } else {
            global.report_csp_violations(cx, violations, None, None);
        }
    }

    fn process_content_length(&mut self, _request_id: RequestId, size: usize) {
        self.data.reserve(size.saturating_sub(self.data.len()));
    }
}

impl ResourceTimingListener for ModuleContext {
    fn resource_timing_information(&self) -> (InitiatorType, ServoUrl) {
        let initiator_type = InitiatorType::LocalName("module".into());
        let (url, _) = &self.module_request;
        (initiator_type, url.clone())
    }
}

#[expect(unsafe_code)]
#[expect(non_snake_case)]
/// A function to register module hooks (e.g. listening on resolving modules,
/// getting module metadata, getting script private reference and resolving dynamic import)
pub(crate) unsafe fn EnsureModuleHooksInitialized(rt: *mut JSRuntime) {
    unsafe {
        if GetModuleLoadHook(rt).is_some() {
            return;
        }

        SetModuleLoadHook(rt, Some(HostLoadImportedModule));
        SetModuleMetadataHook(rt, Some(HostPopulateImportMeta));
        SetScriptPrivateReferenceHooks(
            rt,
            Some(host_add_ref_top_level_script),
            Some(host_release_top_level_script),
        );
    }
}

#[expect(unsafe_code)]
unsafe extern "C" fn host_add_ref_top_level_script(value: *const Value) {
    let val = unsafe { Rc::from_raw((*value).to_private() as *const BaseScript) };
    std::mem::forget(val.clone());
    std::mem::forget(val);
}

#[expect(unsafe_code)]
unsafe extern "C" fn host_release_top_level_script(value: *const Value) {
    let _val = unsafe { Rc::from_raw((*value).to_private() as *const BaseScript) };
}

#[expect(unsafe_code)]
pub(crate) unsafe fn module_script_from_reference_private<'a>(
    reference_private: Handle<'a, JSVal>,
) -> Option<&'a BaseScript> {
    if reference_private.get().is_undefined() {
        return None;
    }
    unsafe { (reference_private.get().to_private() as *const BaseScript).as_ref() }
}

#[expect(unsafe_code)]
#[expect(non_snake_case)]
/// <https://tc39.es/ecma262/#sec-HostLoadImportedModule>
/// <https://html.spec.whatwg.org/multipage/#hostloadimportedmodule>
unsafe extern "C" fn HostLoadImportedModule(
    cx: *mut RawJSContext,
    referrer: RawHandle<*mut JSScript>,
    module_request: RawHandle<*mut JSObject>,
    host_defined: RawHandleValue,
    payload: RawHandleValue,
    _line_number: u32,
    _column_number: ColumnNumberOneOrigin,
) -> bool {
    // SAFETY: it is safe to construct a JSContext from engine hook.
    let mut cx = unsafe { JSContext::from_ptr(NonNull::new(cx).unwrap()) };
    let mut realm = CurrentRealm::assert(&mut cx);
    let cx = &mut realm;

    let referrer = unsafe { Handle::from_raw(referrer) };
    let module_request = unsafe { Handle::from_raw(module_request) };
    let host_defined = unsafe { Handle::from_raw(host_defined) };
    let payload = unsafe { Handle::from_raw(payload) };

    let jsstr = unsafe { GetModuleRequestSpecifier(cx, module_request) };
    let specifier = unsafe { jsstr_to_string(cx, NonNull::new(jsstr).unwrap()) };

    host_load_imported_module(
        cx,
        referrer,
        module_request,
        specifier,
        host_defined,
        payload,
    );
    true
}

/// <https://searchfox.org/firefox-main/rev/9a8a80db6ce10ffc2fc91a1e25685eed59ce3501/js/loader/ModuleLoaderBase.h#597>
const MODULE_RECORD_SLOT: usize = 0;

#[expect(unsafe_code)]
#[expect(non_snake_case)]
/// <https://tc39.es/ecma262/#sec-hostgetimportmetaproperties>
/// <https://html.spec.whatwg.org/multipage/#hostgetimportmetaproperties>
unsafe extern "C" fn HostPopulateImportMeta(
    cx: *mut RawJSContext,
    module_record: RawHandle<*mut JSObject>,
    meta_object: RawHandle<*mut JSObject>,
) -> bool {
    // SAFETY: it is safe to construct a JSContext from engine hook.
    let mut cx = unsafe { JSContext::from_ptr(NonNull::new(cx).unwrap()) };
    let mut realm = CurrentRealm::assert(&mut cx);
    let global_scope = GlobalScope::from_current_realm(&mut realm);

    // Step 2.
    rooted!(&in(cx) let mut module_private: JSVal);
    unsafe { JS_GetModulePrivate(module_record.get(), module_private.handle_mut()) };
    let base_url = match unsafe { module_script_from_reference_private(module_private.handle()) } {
        Some(module_data) => module_data.base_url.clone(),
        None => global_scope.api_base_url(),
    };

    unsafe {
        let url_string = JS_NewStringCopyN(
            &mut cx,
            base_url.as_str().as_ptr() as *const _,
            base_url.as_str().len(),
        );
        rooted!(&in(cx) let url_string = url_string);

        // Step 3.
        if !JS_DefineProperty4(
            &mut cx,
            Handle::from_raw(meta_object),
            c"url".as_ptr(),
            url_string.handle(),
            JSPROP_ENUMERATE.into(),
        ) {
            return false;
        }

        // Step 5. Let resolveFunction be ! CreateBuiltinFunction(steps, 1, "resolve", « »).
        let resolve_function = DefineFunctionWithReserved(
            &mut cx,
            meta_object.get(),
            c"resolve".as_ptr(),
            Some(import_meta_resolve),
            1,
            JSPROP_ENUMERATE.into(),
        );

        if resolve_function.is_null() {
            return false;
        }

        rooted!(&in(cx) let obj = JS_GetFunctionObject(resolve_function));
        assert!(!obj.is_null());
        SetFunctionNativeReserved(
            obj.get(),
            MODULE_RECORD_SLOT,
            &ObjectValue(module_record.get()),
        );
    }

    true
}

#[expect(unsafe_code)]
unsafe extern "C" fn import_meta_resolve(cx: *mut RawJSContext, argc: u32, vp: *mut JSVal) -> bool {
    // SAFETY: it is safe to construct a JSContext from engine hook.
    let mut cx = unsafe { JSContext::from_ptr(NonNull::new(cx).unwrap()) };
    let mut realm = CurrentRealm::assert(&mut cx);
    let global_scope = GlobalScope::from_current_realm(&mut realm);

    let cx = &mut realm;

    let args = unsafe { CallArgs::from_vp(vp, argc) };

    rooted!(&in(cx) let module_value = unsafe { *GetFunctionNativeReserved(args.callee(), MODULE_RECORD_SLOT) });
    assert!(!module_value.is_undefined());
    rooted!(&in(cx) let module_record = module_value.to_object());
    rooted!(&in(cx) let mut module_private: JSVal);
    unsafe { JS_GetModulePrivate(module_record.get(), module_private.handle_mut()) };
    assert!(!module_private.is_undefined());
    let module_data = unsafe { module_script_from_reference_private(module_private.handle()) };

    // https://html.spec.whatwg.org/multipage/#hostgetimportmetaproperties

    // Step 4.1. Set specifier to ? ToString(specifier).
    let specifier = unsafe {
        let value = HandleValue::from_raw(args.get(0));

        match NonNull::new(ToString(cx, value)) {
            Some(jsstr) => jsstr_to_string(cx, jsstr),
            None => return false,
        }
    };

    // Step 4.2. Let url be the result of resolving a module specifier given moduleScript and specifier.
    let referring_script = module_data.map(|script| ReferringScript {
        script,
        settings_object: unsafe { GlobalScope::from_object(module_record.get()) },
    });
    let url =
        ImportMap::resolve_module_specifier(&global_scope, referring_script.as_ref(), specifier);

    match url {
        Ok(url) => {
            // Step 4.3. Return the serialization of url.
            url.as_str()
                .to_jsval(cx, unsafe { MutableHandleValue::from_raw(args.rval()) });
            true
        },
        Err(error) => {
            throw_dom_exception(cx, &global_scope, error);
            false
        },
    }
}

#[expect(clippy::too_many_arguments)]
/// <https://html.spec.whatwg.org/multipage/#fetch-a-module-worker-script-tree>
/// <https://html.spec.whatwg.org/multipage/#fetch-a-worklet/module-worker-script-graph>
pub(crate) fn fetch_a_module_script_graph(
    cx: &mut JSContext,
    global: &GlobalScope,
    url: UrlWithBlobClaim,
    fetch_client: RequestClient,
    destination: Destination,
    referrer: Referrer,
    credentials_mode: CredentialsMode,
    introduction_type: Option<&'static CStr>,
    on_complete: impl FnOnce(&mut JSContext, Option<Rc<ModuleTree>>) + Clone + 'static,
) {
    let global_scope = DomRoot::from_ref(global);

    // Step 1. Let options be a script fetch options whose cryptographic nonce
    // is the empty string, integrity metadata is the empty string, parser
    // metadata is "not-parser-inserted", credentials mode is credentialsMode,
    // referrer policy is the empty string, and fetch priority is "auto".
    let options = ScriptFetchOptions {
        integrity_metadata: String::new(),
        credentials_mode,
        cryptographic_nonce: String::new(),
        parser_metadata: ParserMetadata::NotParserInserted,
        referrer_policy: ReferrerPolicy::EmptyString,
        fetch_priority: Default::default(),
        render_blocking: false,
    };

    // Step 2. Fetch a single module script given url, fetchClient, destination, options,
    // settingsObject, "client", true, and onSingleFetchComplete as defined below.
    fetch_a_single_module_script(
        cx,
        url,
        fetch_client.clone(),
        global,
        destination,
        options,
        referrer,
        None,
        true,
        introduction_type,
        move |cx, module_tree| {
            let Some(module) = module_tree else {
                // Step 1.1. If result is null, run onComplete given null, and abort these steps.
                return on_complete(cx, None);
            };

            // Step 1.2. Fetch the descendants of and link result given fetchClient, destination,
            // and onComplete.
            fetch_the_descendants_and_link_module_script(
                cx,
                &global_scope,
                module,
                fetch_client,
                destination,
                on_complete,
            );
        },
    );
}

/// <https://html.spec.whatwg.org/multipage/#fetch-a-module-script-tree>
pub(crate) fn fetch_an_external_module_script(
    cx: &mut JSContext,
    url: UrlWithBlobClaim,
    global: &GlobalScope,
    options: ScriptFetchOptions,
    on_complete: impl FnOnce(&mut JSContext, Option<Rc<ModuleTree>>) + Clone + 'static,
) {
    let referrer = global.get_referrer();
    let fetch_client = global.request_client(Some(cx.no_gc()));
    let global_scope = DomRoot::from_ref(global);

    // Step 1. Fetch a single module script given url, settingsObject, "script", options, settingsObject, "client", true,
    // and with the following steps given result:
    fetch_a_single_module_script(
        cx,
        url,
        fetch_client.clone(),
        global,
        Destination::Script,
        options,
        referrer,
        None,
        true,
        Some(IntroductionType::SRC_SCRIPT),
        move |cx, module_tree| {
            let Some(module) = module_tree else {
                // Step 1.1. If result is null, run onComplete given null, and abort these steps.
                return on_complete(cx, None);
            };

            // Step 1.2. Fetch the descendants of and link result given settingsObject, "script", and onComplete.
            fetch_the_descendants_and_link_module_script(
                cx,
                &global_scope,
                module,
                fetch_client,
                Destination::Script,
                on_complete,
            );
        },
    );
}

/// <https://html.spec.whatwg.org/multipage/#fetch-a-modulepreload-module-script-graph>
pub(crate) fn fetch_a_modulepreload_module(
    cx: &mut JSContext,
    url: UrlWithBlobClaim,
    destination: Destination,
    global: &GlobalScope,
    options: ScriptFetchOptions,
    on_complete: impl FnOnce(&mut JSContext, bool) + 'static,
) {
    let referrer = global.get_referrer();
    let fetch_client = global.request_client(Some(cx.no_gc()));
    let global_scope = DomRoot::from_ref(global);

    // Note: There is a specification inconsistency, `fetch_a_single_module_script` doesn't allow
    // fetching top level JSON/CSS/Text module scripts, but should be possible when preloading.
    let module_type = match destination {
        Destination::Json => Some(ModuleType::JSON),
        Destination::Style => Some(ModuleType::CSS),
        Destination::Text => Some(ModuleType::Text),
        _ => None,
    };

    // Step 1. Fetch a single module script given url, settingsObject, destination, options, settingsObject,
    // "client", true, and with the following steps given result:
    fetch_a_single_module_script(
        cx,
        url,
        fetch_client.clone(),
        global,
        destination,
        options,
        referrer,
        module_type,
        true,
        Some(IntroductionType::SRC_SCRIPT),
        move |cx, result| {
            // Step 1. Run onComplete given result.
            on_complete(cx, result.is_none());

            // Step 2. Assert: settingsObject's global object implements Window.
            assert!(global_scope.is::<Window>());

            // Step 3. If result is not null, optionally fetch the descendants of and link result
            // given settingsObject, destination, and an empty algorithm.
            if pref!(dom_allow_preloading_module_descendants) &&
                let Some(module) = result
            {
                fetch_the_descendants_and_link_module_script(
                    cx,
                    &global_scope,
                    module,
                    fetch_client,
                    destination,
                    |_, _| {},
                );
            }
        },
    );
}

#[expect(clippy::too_many_arguments)]
/// <https://html.spec.whatwg.org/multipage/#fetch-an-inline-module-script-graph>
pub(crate) fn fetch_inline_module_script(
    cx: &mut JSContext,
    global: &GlobalScope,
    module_script_text: Cow<'_, str>,
    url: ServoUrl,
    options: ScriptFetchOptions,
    line_number: u32,
    introduction_type: Option<&'static CStr>,
    on_complete: impl FnOnce(&mut JSContext, Option<Rc<ModuleTree>>) + Clone + 'static,
) -> RootedTraceableBox<Rc<ModuleTree>> {
    let mut realm = enter_auto_realm(cx, global);
    let cx = &mut realm.current_realm();

    // Step 1. Let script be the result of creating a JavaScript module script using sourceText, settingsObject, baseURL, and options.
    let script = RootedTraceableBox::new(ModuleTree::create_a_javascript_module_script(
        cx,
        module_script_text,
        global,
        &url,
        options,
        false,
        line_number,
        introduction_type,
        ModuleBytecode::Disabled,
    ));
    let fetch_client = global.request_client(Some(cx.no_gc()));

    // Step 2. Fetch the descendants of and link script, given settingsObject, "script", and onComplete.
    fetch_the_descendants_and_link_module_script(
        cx,
        global,
        script.clone(),
        fetch_client,
        Destination::Script,
        on_complete,
    );

    script
}

/// <https://html.spec.whatwg.org/multipage/#fetch-the-descendants-of-and-link-a-module-script>
fn fetch_the_descendants_and_link_module_script(
    cx: &mut JSContext,
    global: &GlobalScope,
    module_script: Rc<ModuleTree>,
    fetch_client: RequestClient,
    destination: Destination,
    on_complete: impl FnOnce(&mut JSContext, Option<Rc<ModuleTree>>) + Clone + 'static,
) {
    // Step 1. Let record be moduleScript's record.
    // Step 2. If record is null, then:
    let Some(record) = module_script.record() else {
        let parse_error = module_script.parse_error().unwrap();

        // Step 2.1. Set moduleScript's error to rethrow to moduleScript's parse error.
        module_script.set_rethrow_error(parse_error.handle());

        // Step 2.2. Run onComplete given moduleScript.
        on_complete(cx, Some(module_script));

        // Step 2.3. Return.
        return;
    };

    // Step 3. Let state be Record
    // { [[ErrorToRethrow]]: null, [[Destination]]: destination, [[PerformFetch]]: null, [[FetchClient]]: fetchClient }.
    let state = Box::new(LoadState {
        destination,
        fetch_client,
        module_script: DomRefCell::new(Some(module_script)),
        on_complete: DomRefCell::new(Some(Box::new(on_complete))),
    });

    // TODO Step 4. If performFetch was given, set state.[[PerformFetch]] to performFetch.

    let mut realm = enter_auto_realm(cx, global);
    let cx = &mut realm.current_realm();

    // Step 5. Let loadingPromise be record.LoadRequestedModules(state).
    load_requested_modules(cx, record.handle(), state);
}

/// <https://html.spec.whatwg.org/multipage/#fetch-a-single-module-script>
#[expect(clippy::too_many_arguments)]
pub(crate) fn fetch_a_single_module_script(
    cx: &mut JSContext,
    url: UrlWithBlobClaim,
    fetch_client: RequestClient,
    global: &GlobalScope,
    destination: Destination,
    options: ScriptFetchOptions,
    referrer: Referrer,
    module_type: Option<ModuleType>,
    is_top_level: bool,
    introduction_type: Option<&'static CStr>,
    on_complete: impl FnOnce(&mut JSContext, Option<Rc<ModuleTree>>) + 'static,
) {
    // Step 1. Let moduleType be "javascript-or-wasm".
    // Step 2. If moduleRequest was given, then set moduleType to the result of running the
    // module type from module request steps given moduleRequest.
    let module_type = module_type.unwrap_or(ModuleType::JavaScript);

    // TODO Step 3. Assert: the result of running the module type allowed steps given moduleType and settingsObject is true.
    // Otherwise, we would not have reached this point because a failure would have been raised
    // when inspecting moduleRequest.[[Attributes]] in HostLoadImportedModule or fetch a single imported module script.

    let module_request = (url.url(), module_type);

    // Step 4. Let moduleMap be settingsObject's module map.
    let occupied = global.with_module_map(|module_map| {
        let mut module_map_borrow = module_map.safe_borrow_mut(cx);

        let entry = module_map_borrow.entry(module_request.clone());

        match entry {
            Entry::Occupied(mut entry) => {
                match entry.get_mut() {
                    // Step 5. If moduleMap[(url, moduleType)] is a module script, run onComplete given
                    // moduleMap[(url, moduleType)], and return.
                    ModuleStatus::Loaded(module_tree) => {
                        let module = module_tree.clone();
                        drop(module_map_borrow);
                        on_complete(cx, Some(module));
                    },
                    // Step 6. If moduleMap[(url, moduleType)] is a list, append onComplete to
                    // moduleMap[(url, moduleType)], and return.
                    ModuleStatus::Fetching(callbacks) => {
                        callbacks.push(Box::new(on_complete));
                    },
                }
                true
            },
            // Step 7. Set moduleMap[(url, moduleType)] to « onComplete ».
            Entry::Vacant(entry) => {
                entry.insert(ModuleStatus::Fetching(vec![Box::new(on_complete)]));
                false
            },
        }
    });

    if occupied {
        return;
    }

    // We only need a policy container when fetching the root of a module worker.
    let policy_container = (is_top_level && global.is::<WorkerGlobalScope>())
        .then(|| fetch_client.policy_container.clone());

    // Step 8. Let request be a new request whose URL is url, mode is "cors", referrer is referrer, and client is fetchClient.

    // Step 10. If destination is "worker", "sharedworker", or "serviceworker", and isTopLevel is true,
    // then set request's mode to "same-origin".
    let mode = match destination {
        Destination::Worker | Destination::SharedWorker if is_top_level => RequestMode::SameOrigin,
        _ => RequestMode::CorsMode,
    };

    // Step 9. Set request's destination to the result of running the
    // fetch destination from module type steps given destination and moduleType.
    let destination = match module_type {
        ModuleType::JSON => Destination::Json,
        ModuleType::CSS => Destination::Style,
        ModuleType::Text => Destination::Text,
        ModuleType::Bytes => unreachable!("Not in ESR153"),
        ModuleType::JavaScript | ModuleType::Unknown => destination,
    };

    // TODO Step 11. Set request's initiator type to "script".

    // Step 12. Set up the module script request given request and options.
    let request = RequestBuilder::new(global.webview_id(), url, referrer)
        .destination(destination)
        .parser_metadata(options.parser_metadata)
        .integrity_metadata(options.integrity_metadata.clone())
        .credentials_mode(options.credentials_mode)
        .referrer_policy(options.referrer_policy)
        .mode(mode)
        .cryptographic_nonce_metadata(options.cryptographic_nonce.clone())
        .client(fetch_client)
        .pipeline_id(Some(global.pipeline_id()));

    let context = ModuleContext {
        data: Vec::new(),
        metadata: None,
        module_request,
        options,
        status: Ok(()),
        introduction_type,
        policy_container,
    };

    let task_source = global.task_manager().networking_task_source().to_sendable();
    global.fetch(request, context, task_source);
}

/// <https://html.spec.whatwg.org/multipage/#specifier-resolution-record>
#[derive(Default, Eq, Hash, JSTraceable, MallocSizeOf, PartialEq)]
pub(crate) struct ResolvedModule {
    /// <https://html.spec.whatwg.org/multipage/#specifier-resolution-record-serialized-base-url>
    pub(crate) base_url: String,
    /// <https://html.spec.whatwg.org/multipage/#specifier-resolution-record-specifier>
    pub(crate) specifier: String,
    /// <https://html.spec.whatwg.org/multipage/#specifier-resolution-record-as-url>
    #[no_trace]
    pub(crate) specifier_url: Option<ServoUrl>,
}

impl ResolvedModule {
    pub(crate) fn new(
        base_url: String,
        specifier: String,
        specifier_url: Option<ServoUrl>,
    ) -> Self {
        Self {
            base_url,
            specifier,
            specifier_url,
        }
    }
}
