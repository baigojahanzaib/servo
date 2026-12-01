/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::reflect_dom_object;
use script_bindings::str::{DOMString, USVString};

use crate::dom::bindings::codegen::Bindings::PublicKeyCredentialBinding::PublicKeyCredentialMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::root::DomRoot;
use crate::dom::credentialmanagement::credential::Credential;
use crate::dom::globalscope::GlobalScope;
use js::realm::CurrentRealm;
use crate::dom::promise::{Promise, RootedPromise};
use crate::dom::window::Window;

/// Surface-parity shell — the interface exists and behaves like a Chrome
/// object family member for detection purposes. No credential backend.
#[dom_struct]
pub(crate) struct PublicKeyCredential {
    credential: Credential,
}

impl PublicKeyCredential {
    fn new_inherited() -> PublicKeyCredential {
        PublicKeyCredential {
            credential: Credential::new_inherited(USVString::new(), DOMString::from_static("public-key")),
        }
    }

    #[expect(dead_code)]
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<PublicKeyCredential> {
        reflect_dom_object(cx, Box::new(PublicKeyCredential::new_inherited()), global)
    }
}

impl PublicKeyCredentialMethods<DomTypeHolder> for PublicKeyCredential {
    /// <https://w3c.github.io/webauthn/#dom-publickeycredential-isuserverifyingplatformauthenticatoravailable>
    fn IsUserVerifyingPlatformAuthenticatorAvailable(
        cx: &mut CurrentRealm,
        _global: &Window,
    ) -> RootedPromise {
        // No platform authenticator — resolve false, matching a desktop
        // without biometric hardware rather than erroring.
        let promise = Promise::new_in_realm(cx);
        promise.resolve_native(cx, &false);
        promise
    }
}
