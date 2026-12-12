/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};
use stylo_dom::ElementState;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::document::Document;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList;
use html5ever::local_name;
use crate::dom::bindings::codegen::Bindings::SVGGraphicsElementBinding::SVGGraphicsElementMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
use crate::dom::node::node::NodeTraits;

#[dom_struct]
pub(crate) struct SVGGraphicsElement {
    svgelement: SVGElement,
}

impl SVGGraphicsElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGGraphicsElement {
        SVGGraphicsElement::new_inherited_with_state(
            ElementState::empty(),
            tag_name,
            prefix,
            document,
        )
    }

    pub(crate) fn new_inherited_with_state(
        state: ElementState,
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGGraphicsElement {
        SVGGraphicsElement {
            svgelement: SVGElement::new_inherited_with_state(state, tag_name, prefix, document),
        }
    }
}

impl SVGGraphicsElement {
    /// The nearest ancestor (or self) that is an svg root establishing the
    /// viewport this element renders in.
    fn nearest_svg_root(&self) -> Option<DomRoot<crate::dom::svg::svgsvgelement::SVGSVGElement>> {
        let mut current = self.upcast::<crate::dom::node::Node>().GetParentNode();
        while let Some(node) = current {
            if let Some(svg) = node.downcast::<crate::dom::svg::svgsvgelement::SVGSVGElement>() {
                return Some(DomRoot::from_ref(svg));
            }
            current = node.GetParentNode();
        }
        None
    }
}

impl VirtualMethods for SVGGraphicsElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGGraphicsElementMethods<crate::DomTypeHolder> for SVGGraphicsElement {

    /// <https://svgwg.org/svg2-draft/>
    fn Transform(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedTransformList> {
        self.upcast::<SVGElement>().animated_transform_list(cx, &local_name!("transform"))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGGraphicsElement__getBBox>
    fn GetBBox(
        &self,
        cx: &mut js::context::JSContext,
        options: &crate::dom::bindings::codegen::Bindings::SVGGraphicsElementBinding::SVGBoundingBoxOptions,
    ) -> DomRoot<crate::dom::domrect::DOMRect> {
        let win = self.upcast::<crate::dom::node::Node>().owner_window();
        // With fill, stroke and markers all excluded, the bounding box is
        // empty regardless of the geometry.
        if !options.fill && !options.stroke && !options.markers {
            return crate::dom::domrect::DOMRect::new(cx, win.upcast(), 0.0, 0.0, 0.0, 0.0);
        }
        let (x, y, width, height) = self
            .nearest_svg_root()
            .and_then(|svg| svg.shadow_local_bbox(cx, self.upcast::<crate::dom::element::Element>()))
            .map(|(x, y, w, h)| (x as f64, y as f64, w as f64, h as f64))
            .unwrap_or_default();
        crate::dom::domrect::DOMRect::new(cx, win.upcast(), x, y, width, height)
    }
}

