/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::MutableHandleValue;
use script_bindings::reflector::{Reflector, reflect_dom_object};
use servo_config::pref;

use crate::dom::bindings::codegen::Bindings::NavigatorUADataBinding::{
    NavigatorUABrandVersion, NavigatorUADataMethods, UADataValues,
};
use crate::dom::bindings::frozenarray::CachedFrozenArray;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::promise::RootedPromise;

/// <https://wicg.github.io/ua-client-hints/#navigatoruadata>
///
/// Values are derived from the same UA string the network stack sends
/// (pref user_agent / the shell's spoofed UA), so the JS surface can never
/// contradict the wire surface. High-entropy values that servo cannot
/// honestly know (architecture/bitness/model/wow64) follow the spec's
/// "empty when unknown" rule.
#[dom_struct]
pub(crate) struct NavigatorUAData {
    reflector_: Reflector,
    brands: CachedFrozenArray,
    mobile: bool,
    platform: DOMString,
    ua_full_version: DOMString,
}

impl NavigatorUAData {
    fn new_in_scope() -> NavigatorUAData {
        let ua = pref!(user_agent);
        let (platform, mobile) = if ua.contains("Windows") {
            ("Windows", false)
        } else if ua.contains("Macintosh") || ua.contains("Mac OS") {
            ("macOS", false)
        } else if ua.contains("Android") {
            ("Android", true)
        } else if ua.contains("Linux") {
            ("Linux", false)
        } else {
            ("", false)
        };
        // Extract the browser version from the "Chrome/<ver>" token; the
        // brands list uses it for Chromium/Google Chrome entries.
        let version = ua
            .split("Chrome/")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|v| v.split('.').next())
            .unwrap_or("")
            .to_owned();
        NavigatorUAData {
            reflector_: Reflector::new(),
            brands: CachedFrozenArray::new(),
            mobile,
            platform: DOMString::from(platform),
            ua_full_version: DOMString::from(version),
        }
    }

    pub(crate) fn create(
        cx: &mut js::context::JSContext,
        global: &GlobalScope,
    ) -> DomRoot<NavigatorUAData> {
        reflect_dom_object(cx, Box::new(NavigatorUAData::new_in_scope()), global)
    }

    fn brand_versions(&self) -> Vec<NavigatorUABrandVersion> {
        let major = self.ua_full_version.clone();
        vec![
            NavigatorUABrandVersion {
                brand: DOMString::from("Not/A)Brand"),
                version: DOMString::from("99"),
            },
            NavigatorUABrandVersion {
                brand: DOMString::from("Chromium"),
                version: major.clone(),
            },
            NavigatorUABrandVersion {
                brand: DOMString::from("Google Chrome"),
                version: major,
            },
        ]
    }
}

impl NavigatorUADataMethods<crate::DomTypeHolder> for NavigatorUAData {
    /// <https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-brands>
    fn Brands(&self, cx: &mut js::context::JSContext, retval: MutableHandleValue) {
        self.brands.get_or_init(cx, || self.brand_versions(), retval);
    }

    /// <https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-mobile>
    fn Mobile(&self) -> bool {
        self.mobile
    }

    /// <https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-platform>
    fn Platform(&self) -> DOMString {
        self.platform.clone()
    }

    /// <https://wicg.github.io/ua-client-hints/#dom-navigatoruadata-gethighentropyvalues>
    fn GetHighEntropyValues(
        &self,
        realm: &mut JSContext,
        hints: Vec<DOMString>,
    ) -> RootedPromise {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        let mut values = UADataValues::default();
        for hint in &hints {
            match &*hint.str() {
                // servo has no honest source for these; spec defines them as
                // the empty string / false when unknown.
                "architecture" | "bitness" | "model" | "wow64" => {},
                "platform" => values.platform = self.platform.clone(),
                "platformVersion" => values.platformVersion = DOMString::from(""),
                "uaFullVersion" => values.uaFullVersion = self.ua_full_version.clone(),
                _ => {},
            }
        }
        values.brands = self.brand_versions();
        values.mobile = self.mobile;
        let promise = crate::dom::promise::Promise::new_in_realm(realm);
        promise.resolve_native(realm, &values);
        promise
    }
}
