/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::reflect_dom_object;
use servo_constellation_traits::ScriptToConstellationMessage;

use crate::conversions::Convert;
use crate::dom::bindings::codegen::Bindings::WakeLockBinding::{
    WakeLockSentinelMethods, WakeLockType,
};
use crate::dom::bindings::root::DomRoot;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::promise::{Promise, RootedPromise};

/// <https://w3c.github.io/screen-wake-lock/#the-wakelocksentinel-interface>
#[dom_struct]
pub(crate) struct WakeLockSentinel {
    eventtarget: EventTarget,
    released: Cell<bool>,
    type_: WakeLockType,
}

impl WakeLockSentinel {
    pub(crate) fn new_inherited(type_: WakeLockType) -> Self {
        Self {
            eventtarget: EventTarget::new_inherited(),
            released: Cell::new(false),
            type_,
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        global: &GlobalScope,
        type_: WakeLockType,
    ) -> DomRoot<Self> {
        reflect_dom_object(cx, Box::new(Self::new_inherited(type_)), global)
    }
}

impl WakeLockSentinelMethods<crate::DomTypeHolder> for WakeLockSentinel {
    /// <https://w3c.github.io/screen-wake-lock/#dom-wakelocksentinel-released>
    fn Released(&self) -> bool {
        self.released.get()
    }

    /// <https://w3c.github.io/screen-wake-lock/#dom-wakelocksentinel-type>
    fn Type(&self) -> WakeLockType {
        self.type_
    }

    /// <https://w3c.github.io/screen-wake-lock/#dom-wakelocksentinel-release>
    fn Release(&self, cx: &mut JSContext) -> RootedPromise {
        let promise = Promise::new_in_realm(&mut js::realm::CurrentRealm::assert(cx));
        // Releasing an already-released sentinel must not re-send the message:
        // a duplicate ReleaseWakeLock could drop a *later* acquisition of the
        // same lock type in the constellation's bookkeeping.
        if !self.released.get() {
            self.released.set(true);
            self.global()
                .as_window()
                .send_to_constellation(ScriptToConstellationMessage::ReleaseWakeLock(
                    self.type_.convert(),
                ));
            self.upcast::<EventTarget>()
                .fire_event(cx, atom!("release"));
        }
        promise.resolve_native(cx, &());
        promise
    }

    // <https://w3c.github.io/screen-wake-lock/#dom-wakelocksentinel-onrelease>
    event_handler!(release, GetOnrelease, SetOnrelease);
}
