/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};

use crate::dom::bindings::inheritance::Castable;
use crate::dom::document::Document;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgtextcontentelement::SVGTextContentElement;
use crate::dom::bindings::codegen::Bindings::SVGTextPositioningElementBinding::SVGTextPositioningElementMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::svg::svganimatedlengthlist::SVGAnimatedLengthList;
use crate::dom::svg::svganimatednumberlist::SVGAnimatedNumberList;
use crate::dom::svg::svgelement::SVGElement;
use html5ever::local_name;

#[dom_struct]
pub(crate) struct SVGTextPositioningElement {
    svgtextcontentelement: SVGTextContentElement,
}

impl SVGTextPositioningElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGTextPositioningElement {
        SVGTextPositioningElement {
            svgtextcontentelement: SVGTextContentElement::new_inherited(tag_name, prefix, document),
        }
    }
}

impl VirtualMethods for SVGTextPositioningElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGTextContentElement>() as &dyn VirtualMethods)
    }
}

impl SVGTextPositioningElementMethods<crate::DomTypeHolder> for SVGTextPositioningElement {
    /// <https://svgwg.org/svg2-draft/>
    fn X(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLengthList> {
        self.upcast::<SVGElement>().animated_length_list(cx, &local_name!("x"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Y(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLengthList> {
        self.upcast::<SVGElement>().animated_length_list(cx, &local_name!("y"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Dx(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLengthList> {
        self.upcast::<SVGElement>().animated_length_list(cx, &local_name!("dx"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Dy(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLengthList> {
        self.upcast::<SVGElement>().animated_length_list(cx, &local_name!("dy"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Rotate(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumberList> {
        self.upcast::<SVGElement>().animated_number_list(cx, &local_name!("rotate"))
    }
}
