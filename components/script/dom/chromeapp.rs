/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::globalscope::GlobalScope;
use crate::dom::bindings::codegen::Bindings::ChromeBinding::ChromeAppMethods;
#[dom_struct]
pub(crate) struct ChromeApp {
    reflector_: Reflector,
}

impl ChromeApp {
    fn new_inherited() -> ChromeApp {
        ChromeApp {
            reflector_: Reflector::new(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<ChromeApp> {
        reflect_dom_object(cx, Box::new(ChromeApp::new_inherited()), global)
    }
}

impl ChromeAppMethods<crate::DomTypeHolder> for ChromeApp {
    fn IsInstalled(&self) -> bool {
        false
    }
}

