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
use crate::dom::svg::svggraphicselement::SVGGraphicsElement;
use crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio;
use crate::dom::svg::svganimatedrect::SVGAnimatedRect;
use crate::dom::svg::svgelement::SVGElement;
use html5ever::local_name;
use crate::dom::bindings::codegen::Bindings::SVGSymbolElementBinding::SVGSymbolElementMethods;

#[dom_struct]
pub(crate) struct SVGSymbolElement {
    svggraphicselement: SVGGraphicsElement,
}

impl SVGSymbolElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGSymbolElement {
        SVGSymbolElement {
            svggraphicselement: SVGGraphicsElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGSymbolElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGSymbolElement::new_inherited(
                local_name, prefix, document,
            )),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGSymbolElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGGraphicsElement>() as &dyn VirtualMethods)
    }
}

impl SVGSymbolElementMethods<crate::DomTypeHolder> for SVGSymbolElement {

    /// <https://svgwg.org/svg2-draft/>
    fn ViewBox(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedRect> {
        self.upcast::<SVGElement>().animated_rect(cx, &local_name!("viewBox"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PreserveAspectRatio(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        self.upcast::<SVGElement>().animated_preserve_aspect_ratio(cx)
    }

}
