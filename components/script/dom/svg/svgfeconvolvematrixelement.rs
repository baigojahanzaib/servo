/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGFEConvolveMatrixElementBinding::SVGFEConvolveMatrixElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svganimatedinteger::SVGAnimatedInteger;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;

#[dom_struct]
pub(crate) struct SVGFEConvolveMatrixElement {
    svgelement: SVGElement,
}

impl SVGFEConvolveMatrixElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGFEConvolveMatrixElement {
        SVGFEConvolveMatrixElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGFEConvolveMatrixElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGFEConvolveMatrixElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGFEConvolveMatrixElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGFEConvolveMatrixElementMethods<crate::DomTypeHolder> for SVGFEConvolveMatrixElement {
    /// <https://svgwg.org/svg2-draft/>
    fn OrderX(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedInteger> {
        self.upcast::<SVGElement>().animated_integer_pair(cx, &local_name!("order"), 3, 0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn OrderY(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedInteger> {
        self.upcast::<SVGElement>().animated_integer_pair(cx, &local_name!("order"), 3, 1)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn TargetX(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedInteger> {
        self.upcast::<SVGElement>().animated_integer(cx, &local_name!("targetX"), 0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn TargetY(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedInteger> {
        self.upcast::<SVGElement>().animated_integer(cx, &local_name!("targetY"), 0)
    }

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
    fn Divisor(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("divisor"), 1.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Bias(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("bias"), 0.0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn KernelUnitLengthX(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number_pair(cx, &local_name!("kernelUnitLength"), 0.0, 0)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn KernelUnitLengthY(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number_pair(cx, &local_name!("kernelUnitLength"), 0.0, 1)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn EdgeMode(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("edgeMode"), &[(1, "duplicate"), (2, "wrap"), (3, "none")], 1)
    }

}
