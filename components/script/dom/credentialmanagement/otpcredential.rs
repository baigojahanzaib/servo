/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::reflect_dom_object;
use script_bindings::str::{DOMString, USVString};

use crate::dom::bindings::codegen::Bindings::OTPCredentialBinding::OTPCredentialMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::root::DomRoot;
use crate::dom::credentialmanagement::credential::Credential;
use crate::dom::globalscope::GlobalScope;

/// Surface-parity shell — the interface exists and behaves like a Chrome
/// object family member for detection purposes. No credential backend.
#[dom_struct]
pub(crate) struct OTPCredential {
    credential: Credential,
}

impl OTPCredential {
    fn new_inherited() -> OTPCredential {
        OTPCredential {
            credential: Credential::new_inherited(USVString::new(), DOMString::from_static("otp")),
        }
    }

    #[expect(dead_code)]
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<OTPCredential> {
        reflect_dom_object(cx, Box::new(OTPCredential::new_inherited()), global)
    }
}

impl OTPCredentialMethods<DomTypeHolder> for OTPCredential {
}
