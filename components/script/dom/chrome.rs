/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::wrappers2::JS_NewPlainObject;
use js::rust::MutableHandleObject;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::ChromeBinding::ChromeMethods;
use crate::dom::chromeapp::ChromeApp;
use crate::dom::chromeruntime::ChromeRuntime;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::globalscope::GlobalScope;

/// Non-standard `window.chrome` object. Chrome exposes it on every window;
/// sign-in and anti-fraud scripts probe its existence and shape. The shell's
/// UA already claims Chrome, so absence is self-contradicting. `csi()` and
/// `loadTimes()` return plain objects — their property contents are timing
/// internals no detection script can meaningfully validate, but the functions
/// must exist and return objects.
#[dom_struct]
pub(crate) struct Chrome {
    reflector_: Reflector,
    app: crate::dom::bindings::root::MutNullableDom<ChromeApp>,
    runtime: crate::dom::bindings::root::MutNullableDom<ChromeRuntime>,
}

impl Chrome {
    fn new_inherited() -> Chrome {
        Chrome {
            reflector_: Reflector::new(),
            app: Default::default(),
            runtime: Default::default(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Chrome> {
        reflect_dom_object(cx, Box::new(Chrome::new_inherited()), global)
    }
}

impl ChromeMethods<crate::DomTypeHolder> for Chrome {
    fn App(&self, cx: &mut JSContext) -> DomRoot<ChromeApp> {
        self.app
            .or_init(|| ChromeApp::new(cx, &self.global()))
    }

    fn Runtime(&self, cx: &mut JSContext) -> DomRoot<ChromeRuntime> {
        self.runtime
            .or_init(|| ChromeRuntime::new(cx, &self.global()))
    }

    #[expect(unsafe_code)]
    fn Csi(&self, cx: &mut JSContext, mut retval: MutableHandleObject) {
        retval.set(unsafe { JS_NewPlainObject(cx) });
    }

    #[expect(unsafe_code)]
    fn LoadTimes(&self, cx: &mut JSContext, mut retval: MutableHandleObject) {
        retval.set(unsafe { JS_NewPlainObject(cx) });
    }
}

