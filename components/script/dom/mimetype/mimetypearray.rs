/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::{JSContext, NoGC};
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::MimeTypeArrayBinding::MimeTypeArrayMethods;
use crate::dom::bindings::codegen::Bindings::MimeTypeBinding::MimeTypeMethods;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::mimetype::MimeType;
use crate::dom::plugin::Plugin;

#[dom_struct]
pub(crate) struct MimeTypeArray {
    reflector_: Reflector,
    mime_types: Vec<Dom<MimeType>>,
}

impl MimeTypeArray {
    fn new_inherited(mime_types: Vec<Dom<MimeType>>) -> MimeTypeArray {
        MimeTypeArray {
            reflector_: Reflector::new(),
            mime_types,
        }
    }

    /// Chrome exposes exactly two mime type entries — application/pdf and
    /// text/pdf — shared across its five PDF pseudo-plugins. Enumeration is
    /// what scripts probe; the entries are backed by a PDF Viewer plugin
    /// object matching the `PluginArray` surface.
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<MimeTypeArray> {
        let plugin = Plugin::new(
            cx,
            global,
            "PDF Viewer",
            "Portable Document Format",
            "internal-pdf-viewer",
        );
        let mut mime_types = Vec::new();
        for (type_, suffixes) in [("application/pdf", "pdf"), ("text/pdf", "pdf")] {
            let mime_type = MimeType::new(cx, global, type_, "", suffixes, &plugin);
            plugin.add_mime_type(&mime_type);
            mime_types.push(Dom::from_ref(&*mime_type));
        }
        reflect_dom_object(
            cx,
            Box::new(MimeTypeArray::new_inherited(mime_types)),
            global,
        )
    }
}

impl MimeTypeArrayMethods<crate::DomTypeHolder> for MimeTypeArray {
    /// <https://html.spec.whatwg.org/multipage/#dom-mimetypearray-length>
    fn Length(&self) -> u32 {
        self.mime_types.len() as u32
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetypearray-item>
    fn Item(&self, index: u32) -> Option<DomRoot<MimeType>> {
        self.mime_types
            .get(index as usize)
            .map(|m| DomRoot::from_ref(&**m))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetypearray-nameditem>
    fn NamedItem(&self, name: DOMString) -> Option<DomRoot<MimeType>> {
        self.mime_types
            .iter()
            .find(|m| m.Type() == name)
            .map(|m| DomRoot::from_ref(&**m))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-mimetypearray-item>
    fn IndexedGetter(&self, index: u32) -> Option<DomRoot<MimeType>> {
        self.Item(index)
    }

    // check-tidy: no specs after this line
    fn NamedGetter(&self, name: DOMString) -> Option<DomRoot<MimeType>> {
        self.NamedItem(name)
    }

    /// <https://heycam.github.io/webidl/#dfn-supported-property-names>
    fn SupportedPropertyNames(&self, _: &NoGC) -> Vec<DOMString> {
        self.mime_types.iter().map(|m| m.Type()).collect()
    }
}
