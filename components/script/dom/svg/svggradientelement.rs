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
use crate::dom::bindings::codegen::Bindings::SVGGradientElementBinding::SVGGradientElementMethods;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;
use html5ever::local_name;
use crate::dom::bindings::root::DomRoot;
use crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;

#[dom_struct]
pub(crate) struct SVGGradientElement {
    svgelement: SVGElement,
}

impl SVGGradientElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGGradientElement {
        SVGGradientElement::new_inherited_with_state(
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
    ) -> SVGGradientElement {
        SVGGradientElement {
            svgelement: SVGElement::new_inherited_with_state(state, tag_name, prefix, document),
        }
    }
}

impl VirtualMethods for SVGGradientElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGGradientElementMethods<crate::DomTypeHolder> for SVGGradientElement {
    /// <https://svgwg.org/svg2-draft/>
    fn GradientTransform(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedTransformList> {
        self.upcast::<SVGElement>().animated_transform_list(cx, &local_name!("gradientTransform"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn GradientUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("gradientUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 2)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn SpreadMethod(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("spreadMethod"), &[(1, "pad"), (2, "reflect"), (3, "repeat")], 1)
    }
    /// <https://svgwg.org/svg2-draft/linking.html#InterfaceSVGURIReference>
    fn Href(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>()
            .animated_string(cx, &local_name!("href"))
    }

}
