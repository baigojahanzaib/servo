/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGFESpecularLightingElementBinding::SVGFESpecularLightingElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;

#[dom_struct]
pub(crate) struct SVGFESpecularLightingElement {
    svgelement: SVGElement,
}

impl SVGFESpecularLightingElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGFESpecularLightingElement {
        SVGFESpecularLightingElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGFESpecularLightingElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGFESpecularLightingElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGFESpecularLightingElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGFESpecularLightingElementMethods<crate::DomTypeHolder> for SVGFESpecularLightingElement {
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
    fn Result(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>().animated_string(cx, &local_name!("result"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SurfaceScale(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("surfaceScale"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SpecularConstant(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("specularConstant"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SpecularExponent(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("specularExponent"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn KernelUnitLengthX(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number_pair(cx, &local_name!("kernelUnitLength"), 0.0, 0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn KernelUnitLengthY(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number_pair(cx, &local_name!("kernelUnitLength"), 0.0, 1)
    }

}
