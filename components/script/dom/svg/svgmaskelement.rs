/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGMaskElementBinding::SVGMaskElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;

#[dom_struct]
pub(crate) struct SVGMaskElement {
    svgelement: SVGElement,
}

impl SVGMaskElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGMaskElement {
        SVGMaskElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGMaskElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGMaskElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGMaskElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGMaskElementMethods<crate::DomTypeHolder> for SVGMaskElement {
    /// <https://svgwg.org/svg2-draft/>
    fn X(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("x"), -10.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Y(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("y"), -10.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Width(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("width"), 120.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Height(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("height"), 120.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn MaskUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("maskUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 2)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn MaskContentUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("maskContentUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 1)
    }

}
