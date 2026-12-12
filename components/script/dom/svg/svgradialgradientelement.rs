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
use crate::dom::svg::svggradientelement::SVGGradientElement;
use crate::dom::bindings::codegen::Bindings::SVGRadialGradientElementBinding::SVGRadialGradientElementMethods;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svgelement::SVGElement;
use html5ever::local_name;

#[dom_struct]
pub(crate) struct SVGRadialGradientElement {
    svggradientelement: SVGGradientElement,
}

impl SVGRadialGradientElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGRadialGradientElement {
        SVGRadialGradientElement {
            svggradientelement: SVGGradientElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGRadialGradientElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGRadialGradientElement::new_inherited(
                local_name, prefix, document,
            )),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGRadialGradientElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGGradientElement>() as &dyn VirtualMethods)
    }
}

impl SVGRadialGradientElementMethods<crate::DomTypeHolder> for SVGRadialGradientElement {
    /// <https://svgwg.org/svg2-draft/>
    fn Cx(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("cx"), 50.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Cy(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("cy"), 50.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn R(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("r"), 50.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Fx(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("fx"), 50.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Fy(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("fy"), 50.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Fr(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("fr"), 0.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }
}
