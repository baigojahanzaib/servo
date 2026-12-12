/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGComponentTransferFunctionElementBinding::SVGComponentTransferFunctionElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;

#[dom_struct]
pub(crate) struct SVGComponentTransferFunctionElement {
    svgelement: SVGElement,
}

impl SVGComponentTransferFunctionElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGComponentTransferFunctionElement {
        SVGComponentTransferFunctionElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGComponentTransferFunctionElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGComponentTransferFunctionElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGComponentTransferFunctionElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGComponentTransferFunctionElementMethods<crate::DomTypeHolder> for SVGComponentTransferFunctionElement {
    /// <https://svgwg.org/svg2-draft/>
    fn Slope(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("slope"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Intercept(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("intercept"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Amplitude(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("amplitude"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Exponent(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("exponent"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Offset(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("offset"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Type(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("type"), &[(1, "identity"), (2, "table"), (3, "discrete"), (4, "linear"), (5, "gamma")], 1)
    }

}
