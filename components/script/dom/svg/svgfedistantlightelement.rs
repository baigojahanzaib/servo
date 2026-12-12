/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGFEDistantLightElementBinding::SVGFEDistantLightElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;

#[dom_struct]
pub(crate) struct SVGFEDistantLightElement {
    svgelement: SVGElement,
}

impl SVGFEDistantLightElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGFEDistantLightElement {
        SVGFEDistantLightElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGFEDistantLightElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGFEDistantLightElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGFEDistantLightElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGFEDistantLightElementMethods<crate::DomTypeHolder> for SVGFEDistantLightElement {
    /// <https://svgwg.org/svg2-draft/>
    fn Azimuth(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("azimuth"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Elevation(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("elevation"), 0.0)
    }

}
