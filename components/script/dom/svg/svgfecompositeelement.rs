/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGFECompositeElementBinding::SVGFECompositeElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;

#[dom_struct]
pub(crate) struct SVGFECompositeElement {
    svgelement: SVGElement,
}

impl SVGFECompositeElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGFECompositeElement {
        SVGFECompositeElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGFECompositeElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGFECompositeElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGFECompositeElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGFECompositeElementMethods<crate::DomTypeHolder> for SVGFECompositeElement {
    /// <https://svgwg.org/svg2-draft/>
    fn X(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("x"), 0.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Y(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("y"), 0.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Width(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("width"), 100.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Height(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("height"), 100.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn In1(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>().animated_string(cx, &local_name!("in"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn In2(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>().animated_string(cx, &local_name!("in2"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Result(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>().animated_string(cx, &local_name!("result"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn K1(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("k1"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn K2(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("k2"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn K3(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("k3"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn K4(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("k4"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Operator(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("operator"), &[(1, "over"), (2, "in"), (3, "out"), (4, "atop"), (5, "xor"), (6, "arithmetic")], 1)
    }

}
