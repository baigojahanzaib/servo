/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::MimeTypeBinding::MimeTypeMethods;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::plugin::Plugin;

#[dom_struct]
pub(crate) struct MimeType {
    reflector_: Reflector,
    type_: DOMString,
    description: DOMString,
    suffixes: DOMString,
    enabled_plugin: Dom<Plugin>,
}

impl MimeType {
    fn new_inherited(
        type_: &str,
        description: &str,
        suffixes: &str,
        enabled_plugin: &Plugin,
    ) -> MimeType {
        MimeType {
            reflector_: Reflector::new(),
            type_: DOMString::from(type_),
            description: DOMString::from(description),
            suffixes: DOMString::from(suffixes),
            enabled_plugin: Dom::from_ref(enabled_plugin),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        global: &GlobalScope,
        type_: &str,
        description: &str,
        suffixes: &str,
        enabled_plugin: &Plugin,
    ) -> DomRoot<MimeType> {
        reflect_dom_object(
            cx,
            Box::new(MimeType::new_inherited(
                type_,
                description,
                suffixes,
                enabled_plugin,
            )),
            global,
        )
    }
}

impl MimeTypeMethods<crate::DomTypeHolder> for MimeType {
    /// <https://html.spec.whatwg.org/multipage/#dom-mimetype-type>
    fn Type(&self) -> DOMString {
        self.type_.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetype-description>
    fn Description(&self) -> DOMString {
        self.description.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetype-suffixes>
    fn Suffixes(&self) -> DOMString {
        self.suffixes.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetype-enabledplugin>
    fn EnabledPlugin(&self) -> DomRoot<Plugin> {
        DomRoot::from_ref(&*self.enabled_plugin)
    }
}
