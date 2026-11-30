/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::{JSContext, NoGC};
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::MimeTypeBinding::MimeTypeMethods;
use crate::dom::bindings::codegen::Bindings::PluginArrayBinding::PluginArrayMethods;
use crate::dom::bindings::codegen::Bindings::PluginBinding::PluginMethods;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::mimetype::MimeType;
use crate::dom::plugin::Plugin;

/// Chrome's stable pseudo-plugin set — identical on every Chrome install
/// since the built-in PDF viewer became non-removable. The enumeration is
/// what sign-in and anti-bot scripts probe; the HTML standard sanctions
/// exposing PDF viewer support this way. Order matches Chrome exactly.
const CHROME_PLUGINS: [(&str, &str); 5] = [
    ("PDF Viewer", "internal-pdf-viewer"),
    ("Chrome PDF Viewer", "internal-pdf-viewer"),
    ("Chromium PDF Viewer", "internal-pdf-viewer"),
    ("Microsoft Edge PDF Viewer", "internal-pdf-viewer"),
    ("WebKit built-in PDF", "internal-pdf-viewer"),
];

const PDF_DESCRIPTION: &str = "Portable Document Format";

#[dom_struct]
pub(crate) struct PluginArray {
    reflector_: Reflector,
    plugins: Vec<Dom<Plugin>>,
}

impl PluginArray {
    fn new_inherited(plugins: Vec<Dom<Plugin>>) -> PluginArray {
        PluginArray {
            reflector_: Reflector::new(),
            plugins,
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<PluginArray> {
        let mut plugins = Vec::new();
        for (name, filename) in CHROME_PLUGINS {
            let plugin = Plugin::new(cx, global, name, PDF_DESCRIPTION, filename);
            for (type_, suffixes) in [("application/pdf", "pdf"), ("text/pdf", "pdf")] {
                let mime_type = MimeType::new(cx, global, type_, "", suffixes, &plugin);
                plugin.add_mime_type(&mime_type);
            }
            plugins.push(Dom::from_ref(&*plugin));
        }
        reflect_dom_object(cx, Box::new(PluginArray::new_inherited(plugins)), global)
    }
}

impl PluginArrayMethods<crate::DomTypeHolder> for PluginArray {
    /// <https://html.spec.whatwg.org/multipage/#dom-pluginarray-refresh>
    fn Refresh(&self, _reload: bool) {}

    /// <https://html.spec.whatwg.org/multipage/#dom-pluginarray-length>
    fn Length(&self) -> u32 {
        self.plugins.len() as u32
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-pluginarray-item>
    fn Item(&self, index: u32) -> Option<DomRoot<Plugin>> {
        self.plugins
            .get(index as usize)
            .map(|p| DomRoot::from_ref(&**p))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-pluginarray-nameditem>
    fn NamedItem(&self, name: DOMString) -> Option<DomRoot<Plugin>> {
        self.plugins
            .iter()
            .find(|p| p.Name() == name)
            .map(|p| DomRoot::from_ref(&**p))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-pluginarray-item>
    fn IndexedGetter(&self, index: u32) -> Option<DomRoot<Plugin>> {
        self.Item(index)
    }

    // check-tidy: no specs after this line
    fn NamedGetter(&self, name: DOMString) -> Option<DomRoot<Plugin>> {
        self.NamedItem(name)
    }

    /// <https://heycam.github.io/webidl/#dfn-supported-property-names>
    fn SupportedPropertyNames(&self, _: &NoGC) -> Vec<DOMString> {
        self.plugins.iter().map(|p| p.Name()).collect()
    }
}
