/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::bindings::codegen::Bindings::SVGStyleElementBinding::SVGStyleElementMethods;
use html5ever::local_name;

#[dom_struct]
pub(crate) struct SVGStyleElement {
    svgelement: SVGElement,
}

impl SVGStyleElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGStyleElement {
        SVGStyleElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGStyleElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGStyleElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGStyleElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGStyleElementMethods<crate::DomTypeHolder> for SVGStyleElement {
    /// <https://svgwg.org/svg2-draft/>
    fn Type(&self) -> script_bindings::str::DOMString {
        self.upcast::<crate::dom::element::Element>()
            .get_string_attribute(&local_name!("type"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetType(&self, cx: &mut js::context::JSContext, value: script_bindings::str::DOMString) {
        let element = self.upcast::<crate::dom::element::Element>();
        let parsed = element.parse_attribute(&html5ever::ns!(), &local_name!("type"), value);
        element.set_attribute(cx, &local_name!("type"), parsed);
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Media(&self) -> script_bindings::str::DOMString {
        self.upcast::<crate::dom::element::Element>()
            .get_string_attribute(&local_name!("media"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetMedia(&self, cx: &mut js::context::JSContext, value: script_bindings::str::DOMString) {
        let element = self.upcast::<crate::dom::element::Element>();
        let parsed = element.parse_attribute(&html5ever::ns!(), &local_name!("media"), value);
        element.set_attribute(cx, &local_name!("media"), parsed);
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Title(&self) -> script_bindings::str::DOMString {
        self.upcast::<crate::dom::element::Element>()
            .get_string_attribute(&local_name!("title"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetTitle(&self, cx: &mut js::context::JSContext, value: script_bindings::str::DOMString) {
        let element = self.upcast::<crate::dom::element::Element>();
        let parsed = element.parse_attribute(&html5ever::ns!(), &local_name!("title"), value);
        element.set_attribute(cx, &local_name!("title"), parsed);
    }
}
