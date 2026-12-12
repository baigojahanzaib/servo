/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};
use js::rust::HandleObject;
use stylo_dom::ElementState;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::bindings::codegen::Bindings::SVGPatternElementBinding::SVGPatternElementMethods;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use html5ever::local_name;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList;
use crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio;
use crate::dom::svg::svganimatedrect::SVGAnimatedRect;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;

#[dom_struct]
pub(crate) struct SVGPatternElement {
    svgelement: SVGElement,
}

impl SVGPatternElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGPatternElement {
        SVGPatternElement {
            svgelement: SVGElement::new_inherited_with_state(
                ElementState::empty(),
                local_name,
                prefix,
                document,
            ),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGPatternElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGPatternElement::new_inherited(
                local_name, prefix, document,
            )),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGPatternElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGPatternElementMethods<crate::DomTypeHolder> for SVGPatternElement {
    /// <https://svgwg.org/svg2-draft/>
    fn ViewBox(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedRect> {
        self.upcast::<SVGElement>().animated_rect(cx, &local_name!("viewBox"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PreserveAspectRatio(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        self.upcast::<SVGElement>().animated_preserve_aspect_ratio(cx)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PatternTransform(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedTransformList> {
        self.upcast::<SVGElement>().animated_transform_list(cx, &local_name!("patternTransform"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn X(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("x"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Y(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("y"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Width(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("width"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Height(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("height"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PatternUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("patternUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 2)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PatternContentUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("patternContentUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 1)
    }

    /// <https://svgwg.org/svg2-draft/linking.html#InterfaceSVGURIReference>
    fn Href(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>()
            .animated_string(cx, &local_name!("href"))
    }

}
