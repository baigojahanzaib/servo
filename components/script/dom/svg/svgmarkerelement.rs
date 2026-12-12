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

use crate::dom::bindings::codegen::Bindings::SVGMarkerElementBinding::SVGMarkerElementMethods;
use crate::dom::svg::svganimatedangle::SVGAnimatedAngle;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::bindings::codegen::Bindings::SVGAngleBinding::SVGAngleMethods;
use crate::dom::svg::svgangle::SVGAngle;
use html5ever::local_name;
use crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio;
use crate::dom::svg::svganimatedrect::SVGAnimatedRect;

#[dom_struct]
pub(crate) struct SVGMarkerElement {
    svgelement: SVGElement,
}

impl SVGMarkerElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGMarkerElement {
        SVGMarkerElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGMarkerElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGMarkerElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGMarkerElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGMarkerElementMethods<crate::DomTypeHolder> for SVGMarkerElement {
    /// <https://svgwg.org/svg2-draft/>
    fn ViewBox(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedRect> {
        self.upcast::<SVGElement>().animated_rect(cx, &local_name!("viewBox"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PreserveAspectRatio(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        self.upcast::<SVGElement>().animated_preserve_aspect_ratio(cx)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn RefX(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("refX"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn RefY(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("refY"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn MarkerWidth(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("markerWidth"), 3.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_NUMBER)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn MarkerHeight(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("markerHeight"), 3.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_NUMBER)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn MarkerUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("markerUnits"), &[(1, "userSpaceOnUse"), (2, "strokeWidth")], 2)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn OrientType(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        // orientType derives from the orient content attribute: the angle
        // keywords map to the orientation types per the marker grammar.
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("orient"), &[(1, "auto"), (3, "auto-start-reverse")], 2)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn OrientAngle(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedAngle> {
        self.upcast::<SVGElement>().animated_angle(cx, &local_name!("orient"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Orient(&self) -> script_bindings::str::DOMString {
        self.upcast::<crate::dom::element::Element>()
            .get_string_attribute(&local_name!("orient"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetOrient(&self, cx: &mut js::context::JSContext, value: script_bindings::str::DOMString) {
        let element = self.upcast::<crate::dom::element::Element>();
        let parsed = element.parse_attribute(&html5ever::ns!(), &local_name!("orient"), value);
        element.set_attribute(cx, &local_name!("orient"), parsed);
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetOrientToAuto(&self, cx: &mut js::context::JSContext) {
        self.SetOrient(cx, script_bindings::str::DOMString::from("auto"));
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SetOrientToAngle(&self, cx: &mut js::context::JSContext, angle: &SVGAngle) {
        let text = angle
            .GetValueAsString()
            .unwrap_or_else(|_| script_bindings::str::DOMString::from("0"));
        self.SetOrient(cx, text);
    }
}
