/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::globalscope::GlobalScope;
use crate::dom::bindings::codegen::Bindings::ChromeBinding::ChromeRuntimeMethods;
#[dom_struct]
pub(crate) struct ChromeRuntime {
    reflector_: Reflector,
}

impl ChromeRuntime {
    fn new_inherited() -> ChromeRuntime {
        ChromeRuntime {
            reflector_: Reflector::new(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<ChromeRuntime> {
        reflect_dom_object(cx, Box::new(ChromeRuntime::new_inherited()), global)
    }
}

impl ChromeRuntimeMethods<crate::DomTypeHolder> for ChromeRuntime {}
