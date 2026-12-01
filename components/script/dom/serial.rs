/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::reflect_dom_object_with_proto;

use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;

/// Empty device-object surface — Chrome defines navigator.serial on every
/// navigator; its presence is probed by sign-in/anti-fraud scripts. No
/// hardware backend exists, so the object intentionally exposes nothing.
#[dom_struct]
pub(crate) struct Serial {
    eventtarget: EventTarget,
}

impl Serial {
    fn new_inherited() -> Serial {
        Serial {
            eventtarget: EventTarget::new_inherited(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Serial> {
        reflect_dom_object_with_proto(cx, Box::new(Serial::new_inherited()), global, None)
    }
}
