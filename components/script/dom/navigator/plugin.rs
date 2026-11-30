/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::{JSContext, NoGC};
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::MimeTypeBinding::MimeTypeMethods;
use crate::dom::bindings::codegen::Bindings::PluginBinding::PluginMethods;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::mimetype::MimeType;

/// A `Plugin` object. Servo implements neither a plugin architecture nor an
/// inline PDF viewer, but the shell presents a Chrome-compatible surface:
/// Chrome exposes exactly five spec-sanctioned PDF pseudo-plugins regardless
/// of system configuration, and sign-in/fingerprinting scripts probe the
/// enumeration. The HTML standard anticipates this pattern (the spec-defined
/// pseudo-plugin mechanism); the values below match Chrome's stable set.
#[dom_struct]
pub(crate) struct Plugin {
    reflector_: Reflector,
    name: DOMString,
    description: DOMString,
    filename: DOMString,
    mime_types: DomRefCell<Vec<Dom<MimeType>>>,
}

impl Plugin {
    fn new_inherited(name: &str, description: &str, filename: &str) -> Plugin {
        Plugin {
            reflector_: Reflector::new(),
            name: DOMString::from(name),
            description: DOMString::from(description),
            filename: DOMString::from(filename),
            mime_types: DomRefCell::new(Vec::new()),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        global: &GlobalScope,
        name: &str,
        description: &str,
        filename: &str,
    ) -> DomRoot<Plugin> {
        reflect_dom_object(
            cx,
            Box::new(Plugin::new_inherited(name, description, filename)),
            global,
        )
    }

    pub(crate) fn add_mime_type(&self, mime_type: &MimeType) {
        self.mime_types.borrow_mut().push(Dom::from_ref(mime_type));
    }
}

impl PluginMethods<crate::DomTypeHolder> for Plugin {
    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-name>
    fn Name(&self) -> DOMString {
        self.name.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-description>
    fn Description(&self) -> DOMString {
        self.description.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-filename>
    fn Filename(&self) -> DOMString {
        self.filename.clone()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-length>
    fn Length(&self) -> u32 {
        self.mime_types.borrow().len() as u32
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-item>
    fn Item(&self, index: u32) -> Option<DomRoot<MimeType>> {
        self.mime_types
            .borrow()
            .get(index as usize)
            .map(|m| DomRoot::from_ref(&**m))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-nameditem>
    fn NamedItem(&self, name: DOMString) -> Option<DomRoot<MimeType>> {
        self.mime_types
            .borrow()
            .iter()
            .find(|m| m.Type() == name)
            .map(|m| DomRoot::from_ref(&**m))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-plugin-item>
    fn IndexedGetter(&self, index: u32) -> Option<DomRoot<MimeType>> {
        self.Item(index)
    }

    // check-tidy: no specs after this line
    fn NamedGetter(&self, name: DOMString) -> Option<DomRoot<MimeType>> {
        self.NamedItem(name)
    }

    /// <https://heycam.github.io/webidl/#dfn-supported-property-names>
    fn SupportedPropertyNames(&self, _: &NoGC) -> Vec<DOMString> {
        self.mime_types
            .borrow()
            .iter()
            .map(|m| m.Type())
            .collect()
    }
}
